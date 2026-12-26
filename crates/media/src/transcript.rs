//! The words of a podcast, an interview or a talk, at the time when they are spoken.

use std::rc::Rc;

use gpui::{App, ElementId, Entity, Role, SharedString, Window, div, prelude::*, px, relative};
use sokkel_gpui::parts::pressable;
use sokkel_gpui::seconds::format_length;
use sokkel_gpui::{
    PaintExt, TextExt, TextRole, Tokens, Weight, col, phrase, probe, row, scroll_state, scrollbar, text_width, tokens,
    word,
};

use crate::follow::{Following, follower};

/// One line: its text, its start in seconds, and the speaker.
#[derive(Clone, Debug, PartialEq)]
pub struct TranscriptLine {
    pub start: f64,
    pub text: SharedString,
    pub speaker: Option<SharedString>,
}

impl TranscriptLine {
    pub fn new(start: f64, text: impl Into<SharedString>) -> Self {
        Self {
            start,
            text: text.into(),
            speaker: None,
        }
    }

    /// The speaker. The name shows above the line when the speaker changes.
    pub fn speaker(mut self, speaker: impl Into<SharedString>) -> Self {
        self.speaker = Some(speaker.into());
        self
    }
}

/// The line at `position`: the last one that has started.
pub fn transcript_line_at(lines: &[TranscriptLine], position: f64) -> Option<usize> {
    lines.iter().rposition(|line| line.start <= position)
}

type Seek = Rc<dyn Fn(&f64, &mut Window, &mut App)>;

/// A transcript that fills its box and scrolls inside it. The current line has the text color and
/// stays in the middle. It does not move while the user scrolls, or for a few seconds after that.
#[derive(IntoElement)]
pub struct Transcript {
    id: ElementId,
    lines: Rc<[TranscriptLine]>,
    position: f64,
    follow: bool,
    seek: Option<Seek>,
}

impl Transcript {
    pub fn new(id: impl Into<ElementId>, lines: impl Into<Rc<[TranscriptLine]>>) -> Self {
        Self {
            id: id.into(),
            lines: lines.into(),
            position: 0.0,
            follow: true,
            seek: None,
        }
    }

    /// The number of seconds from the start of the item.
    pub fn position(mut self, seconds: f64) -> Self {
        self.position = seconds;
        self
    }

    /// Whether the current line stays in the middle.
    pub fn follow(mut self, follow: bool) -> Self {
        self.follow = follow;
        self
    }

    /// Makes each line a button that seeks to its start.
    pub fn on_seek(mut self, seek: impl Fn(&f64, &mut Window, &mut App) + 'static) -> Self {
        self.seek = Some(Rc::new(seek));
        self
    }
}

impl RenderOnce for Transcript {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let name = word(cx, "transcript.label");
        let frame = div()
            .id(self.id.clone())
            .role(Role::Region)
            .aria_label(name.clone())
            .relative()
            .size_full()
            .min_h(px(192.0))
            .child(probe(name));
        if self.lines.is_empty() {
            let none = row()
                .size_full()
                .justify_center()
                .px(px(24.0))
                .text_role(&t, TextRole::Sm)
                .text_color(t.color("muted-foreground"))
                .child(word(cx, "transcript.none"));
            return frame.child(none);
        }
        let scroll = scroll_state(self.id.clone(), window, cx);
        let state = window.use_keyed_state((self.id.clone(), "following"), cx, |_, _| Following::default());
        let at = transcript_line_at(&self.lines, self.position);
        // the web's reading width, 65 figures
        let widest = text_width(&"0".into(), TextRole::Base, &t, window) * 65.0;
        let glide = t.duration("motion-base").mul_f32(2.0);
        let last = self.lines.len() - 1;
        let lines: Vec<_> = (0..self.lines.len())
            .map(|nth| {
                div()
                    .flex_none()
                    .w_full()
                    .max_w(widest)
                    .mx_auto()
                    .px(px(24.0))
                    .when(nth == 0, |line| line.pt(px(32.0)))
                    .when(nth == last, |line| line.pb(px(32.0)))
                    .child(self.line(nth, at == Some(nth), &state, &t, window, cx))
            })
            .collect();
        let scrolled = state.clone();
        let area = col()
            .id((self.id.clone(), "lines"))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .children(lines)
            .children(
                at.filter(|_| self.follow)
                    .map(|at| follower(state, scroll.clone(), at, glide)),
            )
            .on_scroll(move |_, _, cx| Following::pause(&scrolled, cx));
        frame.child(area).child(scrollbar((self.id, "bar"), &scroll, &t))
    }
}

impl Transcript {
    fn line(
        &self,
        nth: usize,
        said: bool,
        state: &Entity<Following>,
        t: &Tokens,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::AnyElement {
        let line = &self.lines[nth];
        let quiet = t.color("muted-foreground");
        let time = SharedString::from(format_length(line.start));
        let before = nth.checked_sub(1).and_then(|nth| self.lines[nth].speaker.as_ref());
        let speaker = line.speaker.clone().filter(|speaker| before != Some(speaker));
        let head = row()
            .gap(px(8.0))
            .when(speaker.is_some() && nth > 0, |head| head.pt(px(16.0)))
            .text_role(t, TextRole::Xs)
            .text_color(quiet)
            .children(speaker.map(|speaker| {
                div()
                    .weight(t, Weight::Medium)
                    .text_color(t.color("foreground"))
                    .child(speaker)
            }))
            .child(div().code_role(t, TextRole::Xs).child(time.clone()));
        let words = div()
            .text_role(t, TextRole::Base)
            .line_height(relative(1.625))
            .text_color(if said { t.color("foreground") } else { quiet })
            .child(line.text.clone());
        let Some(seek) = self.seek.clone() else {
            return col().py(px(6.0)).child(head).child(words).into_any_element();
        };
        let args = [("time", (&time).into()), ("text", (&line.text).into())];
        let name = phrase(cx, "transcript.seek", &args);
        let (start, state) = (line.start, state.clone());
        let (face, own) = pressable((self.id.clone(), format!("line-{nth}")), name, window, cx);
        face.w_full()
            .py(px(6.0))
            .corner(t, "control")
            .aria_selected(said)
            .when(own.visible, |line| line.bg(t.color("hover")))
            .child(head)
            .child(words)
            .on_click(move |_, window, cx| {
                // a press follows again at once
                Following::resume(&state, cx);
                seek(&start, window, cx);
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_said_is_the_last_one_begun() {
        let lines = [0.5, 4.0, 9.25].map(|start| TranscriptLine::new(start, "..."));
        assert_eq!(transcript_line_at(&lines, 0.0), None);
        assert_eq!(transcript_line_at(&lines, 0.5), Some(0));
        assert_eq!(transcript_line_at(&lines, 9.0), Some(1));
        assert_eq!(transcript_line_at(&lines, 60.0), Some(2));
    }
}

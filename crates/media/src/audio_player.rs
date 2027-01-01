//! A recording on one line: play and pause, the time played, the scrubber and the time left. Use it for a clip in a
//! message, a voice note, or an answer that is read aloud. For a track to listen to in full, use a `MediaBar`.

use std::rc::Rc;

use gpui::{App, ElementId, Role, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{probe, row, tokens, word};

use crate::controls::{Position, Scale, Track, play_button, position};

/// The request from a press on an [`AudioPlayer`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AudioChange {
    /// Play or pause. At the end of the recording, play starts it again.
    Playing(bool),
    /// The number of seconds from the start.
    Seek(f64),
}

type Heard = Rc<dyn Fn(&AudioChange, &mut Window, &mut App)>;

/// A recording on one line. The app has the sound, plays it, and stops its other sounds when this one starts.
#[derive(IntoElement)]
pub struct AudioPlayer {
    id: ElementId,
    label: SharedString,
    playing: bool,
    position: f64,
    duration: f64,
    waveform: Option<Rc<[f32]>>,
    card: bool,
    change: Option<Heard>,
}

impl AudioPlayer {
    /// The label is the name of the recording for a screen reader, such as its file name.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            playing: false,
            position: 0.0,
            duration: 0.0,
            waveform: None,
            card: false,
            change: None,
        }
    }

    pub fn playing(mut self, playing: bool) -> Self {
        self.playing = playing;
        self
    }

    /// The position and the length, in seconds. An app that knows the length can give it before the sound loads. While
    /// the length is zero, the user cannot seek.
    pub fn position(mut self, position: f64, duration: f64) -> Self {
        (self.position, self.duration) = (position, duration);
        self
    }

    /// The loudness from start to end, with each level from 0 to 1. It is then the scrubber, in place of a thin
    /// slider.
    pub fn waveform(mut self, levels: impl Into<Rc<[f32]>>) -> Self {
        self.waveform = Some(levels.into());
        self
    }

    /// Puts the player in a quiet card of its own, such as a clip in a message.
    pub fn card(mut self) -> Self {
        self.card = true;
        self
    }

    pub fn on_change(mut self, change: impl Fn(&AudioChange, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

impl RenderOnce for AudioPlayer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let scrub = window.use_keyed_state((self.id.clone(), "scrub"), cx, |_, _| None::<f64>);
        let known = |seconds: f64| if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
        let (duration, playing) = (known(self.duration), self.playing);
        let at = scrub.read(cx).unwrap_or(known(self.position));
        let change = self.change.unwrap_or_else(|| Rc::new(|_, _, _| {}));
        let (toggle, seek) = (change.clone(), change);
        let play = play_button(
            (self.id.clone(), "play"),
            playing,
            [word(cx, "audioPlayer.play"), word(cx, "audioPlayer.pause")],
            Scale::Bar,
            Rc::new(move |window, cx| toggle(&AudioChange::Playing(!playing), window, cx)),
        );
        let track = match self.waveform {
            Some(levels) => Track::Wave {
                levels,
                height: px(24.0),
            },
            None => Track::Line { loaded: Vec::new() },
        };
        let how = Position {
            at,
            duration,
            label: word(cx, "audioPlayer.seek"),
            track,
            large: false,
            on_picture: false,
            seek: Rc::new(move |to, window, cx| seek(&AudioChange::Seek(to), window, cx)),
            scrub: Rc::new(move |to, _, cx| {
                scrub.update(cx, |scrub, cx| {
                    *scrub = to;
                    cx.notify();
                });
            }),
        };
        let position = position((self.id.clone(), "position"), how, window, cx);
        row()
            .id(self.id)
            .role(Role::Group)
            .aria_label(self.label.clone())
            .relative()
            .w_full()
            .min_w_0()
            .gap(t.px(4.0))
            .when(self.card, |el| {
                el.py(t.px(4.0))
                    .pl(t.px(4.0))
                    .pr(t.px(12.0))
                    .rounded(t.radius("surface"))
                    .border_1()
                    .border_color(t.color("border"))
                    .bg(t.color("card"))
            })
            .child(probe(self.label))
            .child(div().flex_none().child(play))
            .child(position.flex_1())
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Context, Render, TestAppContext};

    use super::*;

    struct Shown;

    impl Render for Shown {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            AudioPlayer::new("note", "standup-note.m4a")
                .position(4000.0, 5025.0)
                .waveform([0.5])
                .on_change(|_, _, _| {})
        }
    }

    #[gpui::test]
    fn a_screen_reader_hears_the_recording_and_its_position(cx: &mut TestAppContext) {
        cx.update(sokkel_gpui::init);
        let (_, cx) = cx.add_window_view(|_, _| Shown);
        cx.simulate_accessibility_activation();
        let tree = cx.update(|window, cx: &mut App| {
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json().expect("the tree is on")
        });
        for words in [
            "Group",
            "standup-note.m4a",
            "Button",
            "Play",
            "Slider",
            "Seek",
            "1:06:40 / 1:23:45",
        ] {
            assert!(tree.contains(&format!("\"{words}\"")), "no {words:?} in {tree}");
        }
    }
}

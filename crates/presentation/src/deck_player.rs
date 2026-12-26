//! Deck player (sokkel-design `parts/deck-player`): a deck that follows a narration, with the
//! player of the narration below it. The app plays the sound, and the part keeps its clock.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{App, ElementId, Role, Window, div, prelude::*, px};
use sokkel_gpui::seconds::{format_length, format_remaining};
use sokkel_gpui::{
    AudioScrubber, ButtonVariant, ControlSize, IconButton, MediaSlider, PaintExt, TextExt, TextRole, clock, icons,
    probe, row, tokens, word,
};

use crate::{Deck, DeckCue};

/// How often playing moves the position on.
const TICK: Duration = Duration::from_millis(50);

type Told<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

/// What the narration's player does, the same from its button, its scrubber and the deck's keys.
#[derive(Clone)]
struct Narration {
    id: ElementId,
    position: f64,
    playing: bool,
    duration: f64,
    levels: Option<Rc<[f32]>>,
    on_position: Option<Told<f64>>,
    on_playing: Option<Told<bool>>,
    on_seek: Option<Told<f64>>,
}

impl Narration {
    fn go_to(&self, position: f64, window: &mut Window, cx: &mut App) {
        if let Some(told) = &self.on_position {
            told(&position, window, cx);
        }
    }

    fn seek(&self, to: f64, window: &mut Window, cx: &mut App) {
        let to = to.clamp(0.0, self.duration);
        self.go_to(to, window, cx);
        if let Some(told) = &self.on_seek {
            told(&to, window, cx);
        }
    }

    fn play(&self, playing: bool, window: &mut Window, cx: &mut App) {
        // playing from the end starts over
        if playing && self.duration > 0.0 && self.position >= self.duration {
            self.seek(0.0, window, cx);
        }
        if let Some(told) = &self.on_playing {
            told(&playing, window, cx);
        }
    }

    /// Moves the position on by the time gone since it last did, while it plays. A frame drawn
    /// between two ticks moves nothing, or each move, drawing the next, would leave no rest. A
    /// narration whose length is not known yet stands still.
    fn run(&self, window: &mut Window, cx: &mut App) {
        let last = window.use_keyed_state((self.id.clone(), "last"), cx, |_, _| None::<Instant>);
        if !self.playing || self.duration <= 0.0 {
            last.update(cx, |last, _| *last = None);
            return;
        }
        clock((self.id.clone(), "tick"), TICK, window, cx);
        let now = cx.background_executor().now();
        let gone = last.update(cx, |last, _| {
            let gone = now.duration_since(*last.get_or_insert(now));
            (gone >= TICK / 2).then(|| {
                *last = Some(now);
                gone
            })
        });
        let Some(gone) = gone else { return };
        let to = (self.position + gone.as_secs_f64()).min(self.duration);
        let (narration, ended) = (self.clone(), to >= self.duration);
        window.defer(cx, move |window, cx| {
            narration.go_to(to, window, cx);
            if let Some(told) = narration.on_playing.as_ref().filter(|_| ended) {
                told(&false, window, cx);
            }
        });
    }

    fn card(&self, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let name = word(cx, "deckPlayer.narration");
        let (icon, label) = match self.playing {
            true => (icons::PAUSE, "audioPlayer.pause"),
            false => (icons::PLAY, "audioPlayer.play"),
        };
        let (press, seeks, duration) = (self.clone(), self.clone(), self.duration);
        let seek = move |to: &f64, window: &mut Window, cx: &mut App| seeks.seek(*to, window, cx);
        let track = (self.id.clone(), "position");
        let slider = match &self.levels {
            Some(levels) => AudioScrubber::new(track, levels.clone())
                .position(self.position)
                .duration(duration)
                .height(px(24.0))
                .on_seek(seek)
                .into_any_element(),
            None => MediaSlider::new(track, word(cx, "audioPlayer.seek"))
                .value(self.position)
                .max(duration)
                .steps(5.0, 30.0)
                .written(move |at| format!("{} / {}", format_length(at), format_length(duration)))
                .on_change(seek)
                .into_any_element(),
        };
        let time = |words: String| div().flex_none().w(px(44.0)).child(words);
        row()
            .id(self.id.clone())
            .role(Role::Group)
            .aria_label(name.clone())
            .relative()
            .flex_none()
            .w_full()
            .p(px(4.0))
            .pr(px(12.0))
            .gap(px(8.0))
            .corner(&t, "surface")
            .border_1()
            .border_color(t.color("border"))
            .bg(t.color("card"))
            .child(probe(name))
            .child(
                IconButton::new((self.id.clone(), "play"), icon.filled(), word(cx, label))
                    .variant(ButtonVariant::Default)
                    .size(ControlSize::Md)
                    .on_click(move |_, window, cx| press.play(!press.playing, window, cx)),
            )
            .child(
                row()
                    .flex_1()
                    .min_w_0()
                    .gap(px(8.0))
                    .code_role(&t, TextRole::Xs)
                    .text_color(t.color("muted-foreground"))
                    .child(time(format_length(self.position)).text_right())
                    .child(slider)
                    .child(time(format_remaining(self.position, duration))),
            )
    }
}

#[derive(IntoElement)]
pub struct DeckPlayer {
    deck: Deck,
    cues: Rc<[DeckCue]>,
    narration: Narration,
}

impl DeckPlayer {
    /// A `deck` that follows the `cues` of a narration.
    pub fn new(deck: Deck, cues: impl Into<Rc<[DeckCue]>>) -> Self {
        Self {
            cues: cues.into(),
            narration: Narration {
                id: (deck.id.clone(), "narration").into(),
                position: 0.0,
                playing: false,
                duration: 0.0,
                levels: None,
                on_position: None,
                on_playing: None,
                on_seek: None,
            },
            deck,
        }
    }

    /// Sets the current position of the narration, in seconds.
    pub fn position(mut self, position: f64) -> Self {
        self.narration.position = position;
        self
    }

    /// Sets the length of the narration, in seconds. Use 0 until it is known.
    pub fn duration(mut self, duration: f64) -> Self {
        self.narration.duration = duration.max(0.0);
        self
    }

    pub fn playing(mut self, playing: bool) -> Self {
        self.narration.playing = playing;
        self
    }

    /// Sets the levels of the narration from start to end, each from 0 to 1. They draw its
    /// scrubber.
    pub fn waveform(mut self, levels: impl Into<Rc<[f32]>>) -> Self {
        self.narration.levels = Some(levels.into());
        self
    }

    /// Called with the position while it runs and when it moves. If the sound of an app has its own
    /// clock, give that position to the part, and ignore this call while the sound plays.
    pub fn on_position_change(mut self, told: impl Fn(&f64, &mut Window, &mut App) + 'static) -> Self {
        self.narration.on_position = Some(Rc::new(told));
        self
    }

    /// Called when the narration starts or stops, by its button, by the K key or at its end.
    pub fn on_playing_change(mut self, told: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.narration.on_playing = Some(Rc::new(told));
        self
    }

    /// Called with the position to which the sound must seek, after a key, a button or the
    /// scrubber.
    pub fn on_seek(mut self, told: impl Fn(&f64, &mut Window, &mut App) + 'static) -> Self {
        self.narration.on_seek = Some(Rc::new(told));
        self
    }
}

impl RenderOnce for DeckPlayer {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut narration = self.narration;
        narration.position = narration.position.max(0.0).min(narration.duration);
        narration.run(window, cx);
        let (seeks, card, keys) = (narration.clone(), narration.clone(), narration.clone());
        self.deck
            .timed(self.cues, narration.position)
            .on_seek(move |to, window, cx| seeks.seek(*to, window, cx))
            .foot(move |window, cx| card.card(window, cx))
            .other_key(Rc::new(move |event, window, cx| {
                if event.keystroke.key == "k" && !event.keystroke.modifiers.modified() && !event.is_held {
                    cx.stop_propagation();
                    keys.play(!keys.playing, window, cx);
                }
            }))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use gpui::{Context, Render, TestAppContext};

    use super::*;

    type Heard = Rc<RefCell<Vec<(Option<f64>, Option<bool>)>>>;

    struct Page {
        duration: f64,
        heard: Heard,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (moved, played) = (self.heard.clone(), self.heard.clone());
            DeckPlayer::new(Deck::new("deck", []), [])
                .duration(self.duration)
                .playing(true)
                .on_position_change(move |at, _, _| moved.borrow_mut().push((Some(*at), None)))
                .on_playing_change(move |playing, _, _| played.borrow_mut().push((None, Some(*playing))))
        }
    }

    /// What a player says while it is drawn ten times with `between` them.
    fn heard(duration: f64, between: Duration, cx: &mut TestAppContext) -> usize {
        cx.update(sokkel_gpui::init);
        let heard = Heard::default();
        let page = Page {
            duration,
            heard: heard.clone(),
        };
        let (page, cx) = cx.add_window_view(|_, _| page);
        for _ in 0..10 {
            cx.executor().advance_clock(between);
            page.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
        }
        heard.borrow().len()
    }

    #[gpui::test]
    fn a_frame_drawn_between_two_ticks_moves_nothing(cx: &mut TestAppContext) {
        // a move draws the next frame, so one told each frame would never rest
        assert!(heard(60.0, Duration::from_millis(1), cx) <= 1);
    }

    #[gpui::test]
    fn a_narration_of_no_length_yet_does_not_end(cx: &mut TestAppContext) {
        assert_eq!(heard(0.0, TICK * 2, cx), 0);
    }

    #[gpui::test]
    fn playing_moves_the_position_on(cx: &mut TestAppContext) {
        assert!(heard(60.0, TICK * 2, cx) >= 5);
    }
}

use gpui::{AnyView, App, Context, IntoElement, Render, Window, div, point, prelude::*, px};
use sokkel_gpui_presentation::{ChapterBadge, Deck, DeckPlayer, DeckSlide, DeckStop, DeckView, SlideView};

use super::talk::{TALK_CHAPTERS, captions, cues, levels, talk, timed_chapters};
use crate::{Story, page, still};

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Deck", "Live", (1008.0, 640.0), |_, cx| {
            still(cx, |_, _| Deck::new("deck", talk()).on_fullscreen_change(|_, _, _| {}))
        })
        .act("steps", |stage| stage.keys("tab right right right right right"))
        .act("last", |stage| stage.keys("tab end")),
        Story::new("Deck", "Chapters", (1008.0, 640.0), |_, cx| {
            still(cx, |_, _| {
                Deck::new("deck", chaptered()).first_stop(DeckStop::new(3, 1))
            })
        })
        .light_only(),
        Story::new("Deck", "Presenter", (1056.0, 460.0), |_, cx| {
            still(cx, |_, _| presenter().first_stop(DeckStop::new(2, 0)))
        })
        .act("end", |stage| stage.keys("tab end")),
        Story::new("Deck", "Presenter window", (720.0, 480.0), |_, cx| {
            still(cx, |_, _| {
                presenter().first_stop(DeckStop::new(2, 0)).presenter_window()
            })
        })
        .light_only()
        .act("own", |stage| {
            stage.other_window();
            stage.keys("right right");
        })
        .act("closed", |stage| {
            stage.other_window();
            stage.keys("right p");
        }),
        Story::new("Deck", "Presenter narrow", (420.0, 680.0), |_, cx| {
            still(cx, |_, _| presenter().first_stop(DeckStop::new(3, 2)))
        })
        .light_only(),
        Story::new("Deck", "Fullscreen", (1008.0, 700.0), |_, cx| {
            cx.new(|_| Whole { fullscreen: true }).into()
        })
        .light_only()
        .act("pressed", |stage| stage.press_at(point(px(900.0), px(300.0)), 1))
        .act("presenter", |stage| stage.keys("tab p")),
        Story::new("Deck", "Filled", (760.0, 640.0), |_, cx| {
            still(cx, |_, _| {
                let deck = Deck::new("deck", talk()).first_stop(DeckStop::new(5, 0)).fill();
                div().w_full().flex_1().child(deck)
            })
        })
        .light_only(),
        Story::new("Deck player", "Explainer", (1008.0, 700.0), |_, cx| {
            Narrated::view(29.0 / 8.0, false, cx)
        })
        .act("later", |stage| stage.keys("tab right right right")),
        Story::new("Deck player", "Waveform", (1008.0, 700.0), |_, cx| {
            Narrated::view(39.0 / 8.0, true, cx)
        })
        .light_only()
        .act("captions-off", |stage| stage.keys("tab c")),
    ]
}

fn presenter() -> Deck {
    Deck::new("deck", talk())
        .first_view(DeckView::Presenter)
        .elapsed(754.0)
        .on_fullscreen_change(|_, _, _| {})
}

/// The talk with the badge of the chapter each slide falls in.
fn chaptered() -> Vec<DeckSlide> {
    let badge = |slide: usize| {
        let chapter = TALK_CHAPTERS
            .iter()
            .rposition(|(_, first)| *first <= slide)
            .unwrap_or(0);
        ChapterBadge::new(chapter, TALK_CHAPTERS.len()).title(TALK_CHAPTERS[chapter].0)
    };
    let slides = talk().into_iter().enumerate();
    slides
        .map(|(nth, slide)| slide.overlay(move |_, _, _| badge(nth)))
        .collect()
}

/// An app that gives its deck the whole window.
struct Whole {
    fullscreen: bool,
}

impl Render for Whole {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        Deck::new("deck", talk())
            .first_stop(DeckStop::new(3, 1))
            .elapsed(754.0)
            .fullscreen(self.fullscreen)
            .on_fullscreen_change(move |fullscreen, _, cx| {
                this.update(cx, |this, cx| {
                    this.fullscreen = *fullscreen;
                    cx.notify();
                });
            })
    }
}

/// The talk told in eight seconds, by an app without a sound of its own.
struct Narrated {
    position: f64,
    playing: bool,
    waveform: bool,
}

const SHARE: f64 = 1.0 / 8.0;

impl Narrated {
    fn view(position: f64, waveform: bool, cx: &mut App) -> AnyView {
        cx.new(|_| Self {
            position,
            playing: false,
            waveform,
        })
        .into()
    }
}

impl Render for Narrated {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (moved, played) = (cx.entity(), cx.entity());
        let position = self.position;
        let badge = move |_: &SlideView, _: &mut Window, _: &mut App| {
            ChapterBadge::at(
                timed_chapters().into_iter().map(|(title, at)| (title, at * SHARE)),
                position,
            )
        };
        let deck = Deck::new("deck", talk()).captions(captions(SHARE)).overlay(badge);
        let player = DeckPlayer::new(deck, cues(SHARE))
            .position(position)
            .duration(8.0)
            .playing(self.playing)
            .on_position_change(move |position, _, cx| {
                moved.update(cx, |this, cx| {
                    this.position = *position;
                    cx.notify();
                });
            })
            .on_playing_change(move |playing, _, cx| {
                played.update(cx, |this, cx| {
                    this.playing = *playing;
                    cx.notify();
                });
            });
        page().child(if self.waveform {
            player.waveform(levels())
        } else {
            player
        })
    }
}

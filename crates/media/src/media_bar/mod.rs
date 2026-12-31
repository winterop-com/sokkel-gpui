//! The audio player at the bottom of a screen. It is one line until the user drags its top edge up.
//! Then it has its layout, with the waveform as the scrubber. It can also fill the window. The app
//! plays the sound. The bar draws the given position and reports the presses of the user.

mod deck;
mod growth;
mod layouts;
mod screen;

use std::rc::Rc;

use gpui::{App, ElementId, Role, SharedString, Window, canvas, container_query, div, prelude::*, px};
use sokkel_gpui::{Layer, ResizeEdge, Side, in_the_dark, over_window, tokens, word};

use self::deck::{Deck, Draw, Go, Steps, place};
use self::growth::LINE;
use self::layouts::{Bar, drawn_height};
use self::screen::Screen;
use crate::artwork::Artwork;
use crate::chapters::{
    RESTART_AFTER, chapter_index, chapter_span, next_chapter_start, previous_chapter_start, seek_point, waveform_span,
};
use crate::controls::{MEDIA_RATES, Told};
use crate::queue::RepeatMode;
use crate::sound_visualizer::SoundVisualizer;

pub use self::growth::{MediaBarLayout, rows_height_for};

/// The request from a press on the player.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaChange {
    Playing(bool),
    /// The number of seconds from the start.
    Seek(f64),
    /// The number of seconds to move, which is negative for back.
    Skip(f64),
    Previous,
    Next,
    /// The volume, from 0 to 1.
    Volume(f32),
    Muted(bool),
    Rate(f64),
    Shuffle(bool),
    Repeat(RepeatMode),
    /// The height of the bar in pixels.
    Size(f32),
    Fullscreen(bool),
    /// Whether the lyrics show in the fullscreen view.
    Lyrics(bool),
    /// The look of the visualizer that the user chose in the fullscreen view, by its place in
    /// [`MediaBar::looks`].
    Look(usize),
}

/// The most of the window's height the bar takes.
const WINDOW_SHARE: f32 = 0.5;

#[derive(IntoElement)]
pub struct MediaBar {
    id: ElementId,
    title: SharedString,
    subtitle: Option<SharedString>,
    links: (Option<Go>, Option<Go>),
    artist: Option<SharedString>,
    album: Option<SharedString>,
    year: Option<SharedString>,
    number: Option<(usize, Option<usize>)>,
    artwork: Option<Artwork>,
    playing: bool,
    position: f64,
    duration: f64,
    live: bool,
    chapters: Vec<f64>,
    within_chapter: bool,
    steps: (bool, bool),
    skip: Option<(u32, u32)>,
    rate: Option<f64>,
    rates: Vec<f64>,
    loaded: Vec<(f64, f64)>,
    waveform: Rc<[f32]>,
    visualizer: Option<Draw>,
    ring: Option<Ring>,
    looks: (Rc<[SharedString]>, usize),
    volume: f32,
    muted: bool,
    shuffle: Option<bool>,
    repeat: Option<RepeatMode>,
    extra: Option<Draw>,
    face: Option<Draw>,
    layout: MediaBarLayout,
    size: Option<f32>,
    rest: f32,
    limits: (f32, f32),
    fixed: bool,
    expandable: bool,
    fullscreen: Option<bool>,
    lyrics: Option<Draw>,
    lyrics_name: Option<SharedString>,
    lyrics_shown: Option<bool>,
    actions: Option<Draw>,
    change: Option<Heard>,
}

type Heard = Rc<dyn Fn(&MediaChange, &mut Window, &mut App)>;

/// What plays as a ring, nothing while it has another look.
type Ring = Rc<dyn Fn(&mut Window, &mut App) -> Option<SoundVisualizer>>;

fn drawn<E: IntoElement>(draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> Option<Draw> {
    Some(Rc::new(move |window, cx| draw(window, cx).into_any_element()))
}

impl MediaBar {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: None,
            links: (None, None),
            artist: None,
            album: None,
            year: None,
            number: None,
            artwork: None,
            playing: false,
            position: 0.0,
            duration: 0.0,
            live: false,
            chapters: Vec::new(),
            within_chapter: false,
            steps: (false, false),
            skip: None,
            rate: None,
            rates: MEDIA_RATES.to_vec(),
            loaded: Vec::new(),
            waveform: Rc::new([]),
            visualizer: None,
            ring: None,
            looks: (Rc::new([]), 0),
            volume: 1.0,
            muted: false,
            shuffle: None,
            repeat: None,
            extra: None,
            face: None,
            layout: MediaBarLayout::Rows,
            size: None,
            rest: LINE,
            limits: (LINE, 360.0),
            fixed: false,
            expandable: true,
            fullscreen: None,
            lyrics: None,
            lyrics_name: None,
            lyrics_shown: None,
            actions: None,
            change: None,
        }
    }

    /// The line below the title, when there is room. The default is the artist and the album.
    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }

    /// Makes the title a link, for example to the page of the current item.
    pub fn on_title(mut self, go: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.links.0 = Some(Rc::new(go));
        self
    }

    /// Makes the subtitle a link, for example to the show of an episode.
    pub fn on_subtitle(mut self, go: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.links.1 = Some(Rc::new(go));
        self
    }

    pub fn artist(mut self, artist: impl Into<SharedString>) -> Self {
        self.artist = Some(artist.into());
        self
    }

    pub fn album(mut self, album: impl Into<SharedString>) -> Self {
        self.album = Some(album.into());
        self
    }

    pub fn year(mut self, year: impl Into<SharedString>) -> Self {
        self.year = Some(year.into());
        self
    }

    /// The place of the item in the current list, from 1. With chapters, the bar counts the current
    /// chapter in its place.
    pub fn number(mut self, number: usize, count: impl Into<Option<usize>>) -> Self {
        self.number = Some((number, count.into()));
        self
    }

    /// The cover. Without it, the bar shows a note icon.
    pub fn artwork(mut self, artwork: Artwork) -> Self {
        self.artwork = Some(artwork);
        self
    }

    pub fn playing(mut self, playing: bool) -> Self {
        self.playing = playing;
        self
    }

    /// The position and the length, in seconds. A length of zero is not known yet.
    pub fn position(mut self, position: f64, duration: f64) -> Self {
        (self.position, self.duration) = (position, duration);
        self
    }

    /// Makes this a stream without a length. A mark is in place of the position, and there is no
    /// seek.
    pub fn live(mut self) -> Self {
        self.live = true;
        self
    }

    /// The start of each chapter in seconds. Previous and next then step through the chapters. With
    /// [`MediaBar::steps`], next in the last chapter goes to the next item, and previous at the start of the
    /// first chapter goes to the item before.
    pub fn chapters(mut self, starts: impl IntoIterator<Item = f64>) -> Self {
        self.chapters = starts.into_iter().collect();
        self
    }

    /// Measures the position in the current chapter.
    pub fn within_chapter(mut self) -> Self {
        self.within_chapter = true;
        self
    }

    /// Whether there is an item before this one and an item after it, for the buttons beside play.
    pub fn steps(mut self, previous: bool, next: bool) -> Self {
        self.steps = (previous, next);
        self
    }

    /// Adds buttons that go back and forward by these numbers of seconds.
    pub fn skip(mut self, back: u32, forward: u32) -> Self {
        self.skip = Some((back, forward));
        self
    }

    /// The speed, as a multiple of the normal speed. It adds a menu that changes it.
    pub fn rate(mut self, rate: f64) -> Self {
        self.rate = Some(rate);
        self
    }

    pub fn rates(mut self, rates: impl IntoIterator<Item = f64>) -> Self {
        self.rates = rates.into_iter().collect();
        self
    }

    /// The loaded ranges, in seconds.
    pub fn loaded(mut self, loaded: impl IntoIterator<Item = (f64, f64)>) -> Self {
        self.loaded = loaded.into_iter().collect();
        self
    }

    /// The loudness from start to end, with each level from 0 to 1. It is the scrubber of a tall
    /// bar.
    pub fn waveform(mut self, levels: impl Into<Rc<[f32]>>) -> Self {
        self.waveform = levels.into();
        self
    }

    /// A live picture of the sound, which fills its box. It is faint behind the words when the bar
    /// is tall, and at full strength in the fullscreen view.
    pub fn visualizer<E: IntoElement>(mut self, draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.visualizer = drawn(draw);
        self
    }

    /// One of the library's own visualizers. In the fullscreen view, [`MediaBarLayout::Stage`]
    /// arranges it with the cover. A ring goes around the cover.
    pub fn sound(self, draw: impl Fn(&mut Window, &mut App) -> SoundVisualizer + 'static) -> Self {
        let draw = Rc::new(draw);
        let ring = draw.clone();
        let mut bar = self.visualizer(move |window, cx| draw(window, cx));
        bar.ring = Some(Rc::new(move |window, cx| {
            Some(ring(window, cx)).filter(SoundVisualizer::is_ring)
        }));
        bar
    }

    /// The names of the looks of the app's visualizer, and the current one. The user chooses one in
    /// the fullscreen view, and the bar reports it as [`MediaChange::Look`].
    pub fn looks<I: Into<SharedString>>(mut self, names: impl IntoIterator<Item = I>, drawn: usize) -> Self {
        self.looks = (names.into_iter().map(Into::into).collect(), drawn);
        self
    }

    /// The volume, from 0 to 1.
    pub fn volume(mut self, volume: f32) -> Self {
        self.volume = volume;
        self
    }

    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    /// Adds the shuffle button.
    pub fn shuffle(mut self, on: bool) -> Self {
        self.shuffle = Some(on);
        self
    }

    /// Adds the repeat button. A press goes to the next mode.
    pub fn repeat(mut self, mode: RepeatMode) -> Self {
        self.repeat = Some(mode);
        self
    }

    /// Controls at the end of the bar, such as a queue button or a [`crate::SleepTimerMenu`].
    pub fn extra<E: IntoElement>(mut self, draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.extra = drawn(draw);
        self
    }

    /// The app's own display of the current item. It replaces the words and the position in the bar
    /// with one line and in [`MediaBarLayout::Rows`].
    pub fn face<E: IntoElement>(mut self, draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.face = drawn(draw);
        self
    }

    /// The layout of a taller bar.
    pub fn layout(mut self, layout: MediaBarLayout) -> Self {
        self.layout = layout;
        self
    }

    /// The height in pixels, when the app controls it. Without it, the bar controls its own height.
    pub fn size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }

    /// The height at the start, and after a double click on the edge.
    pub fn default_size(mut self, size: f32) -> Self {
        self.rest = size;
        self
    }

    /// The minimum and the maximum height for a drag.
    pub fn limits(mut self, least: f32, most: f32) -> Self {
        self.limits = (least, most);
        self
    }

    /// Makes the height of the bar fixed.
    pub fn fixed(mut self) -> Self {
        self.fixed = true;
        self
    }

    /// Whether a button opens the fullscreen view.
    pub fn expandable(mut self, expandable: bool) -> Self {
        self.expandable = expandable;
        self
    }

    /// Whether the fullscreen view is open, when the app controls it.
    pub fn fullscreen(mut self, open: bool) -> Self {
        self.fullscreen = Some(open);
        self
    }

    /// The lyrics of the current item, such as [`crate::Lyrics`]. A button in the fullscreen view
    /// shows them in place of the visualizer.
    pub fn lyrics<E: IntoElement>(mut self, draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.lyrics = drawn(draw);
        self
    }

    /// The name of the button that shows the lyrics, such as Transcript.
    pub fn lyrics_name(mut self, name: impl Into<SharedString>) -> Self {
        self.lyrics_name = Some(name.into());
        self
    }

    /// Whether the lyrics show, when the app controls it.
    pub fn lyrics_shown(mut self, shown: bool) -> Self {
        self.lyrics_shown = Some(shown);
        self
    }

    /// Controls for the current item in the fullscreen view, such as a star. They are beside the
    /// line below the title.
    pub fn actions<E: IntoElement>(mut self, draw: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.actions = drawn(draw);
        self
    }

    /// Called on every press. The size, the fullscreen view and the lyrics are also changes. The
    /// bar keeps these itself, unless the app controls them.
    pub fn on_change(mut self, change: impl Fn(&MediaChange, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

/// What the bar keeps for itself while the app does not hold it.
struct Own {
    size: f32,
    fullscreen: bool,
    lyrics: bool,
    /// The seconds under a dragging pointer, as the slider measures them, and the chapter the drag
    /// began in: it is measured in that one even as the next begins to play.
    scrub: Option<(f64, Option<usize>)>,
    width: Option<f32>,
}

impl RenderOnce for MediaBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let rest = self.rest;
        let own = window.use_keyed_state((self.id.clone(), "own"), cx, |_, _| Own {
            size: rest,
            fullscreen: false,
            lyrics: false,
            scrub: None,
            width: None,
        });
        let kept = own.read(cx);
        let viewport = window.viewport_size();
        let width = kept.width.unwrap_or(viewport.width.into());
        let (least, most) = self.limits;
        let most = most.min((f32::from(viewport.height) * WINDOW_SHARE).floor()).max(least);
        let size = self.size.unwrap_or(kept.size).clamp(least, most);
        let open = self.fullscreen.unwrap_or(kept.fullscreen);
        let sung = self.lyrics_shown.unwrap_or(kept.lyrics);
        let scrubbed = kept.scrub;

        let ask: Told<MediaChange> = {
            let (own, heard) = (own.clone(), self.change.clone());
            Rc::new(move |change, window, cx| {
                own.update(cx, |own, cx| {
                    match change {
                        MediaChange::Size(size) => own.size = size,
                        MediaChange::Fullscreen(open) => own.fullscreen = open,
                        MediaChange::Lyrics(shown) => own.lyrics = shown,
                        _ => return,
                    }
                    cx.notify();
                });
                if let Some(heard) = &heard {
                    heard(&change, window, cx);
                }
            })
        };
        let deck = self.deck(scrubbed, &own, ask.clone(), cx);
        let bar = Bar {
            deck: deck.clone(),
            layout: self.layout,
            height: size,
            width,
            // it is drawn once, where it shows
            visualizer: self.visualizer.clone().filter(|_| !open),
            expandable: self.expandable,
        };
        let measured = own.clone();
        let ruler = canvas(
            move |bounds, window, cx| {
                let width = f32::from(bounds.size.width);
                if measured.read(cx).width != Some(width) {
                    let measured = measured.clone();
                    window.defer(cx, move |_, cx| {
                        measured.update(cx, |own, cx| {
                            own.width = Some(width);
                            cx.notify();
                        })
                    });
                }
            },
            |_, _, _, _| {},
        );
        let screen = open.then(|| {
            let word_it = ask.clone();
            let screen = Screen {
                deck: Deck {
                    id: (self.id.clone(), "whole").into(),
                    ..deck
                },
                layout: self.layout,
                room: viewport,
                visualizer: self.visualizer,
                ring: self.ring,
                looks: self.looks,
                lyrics: self.lyrics,
                lyrics_name: self.lyrics_name.unwrap_or_else(|| word(cx, "mediaBar.lyrics")),
                worded: sung,
                word: Rc::new(move |on, window, cx| word_it(MediaChange::Lyrics(on), window, cx)),
                actions: self.actions,
            };
            over_window(Layer::Dialog, move |_, _, cx| in_the_dark(screen, cx))
        });
        let resize = ask.clone();
        let edge = (!self.fixed).then(|| {
            ResizeEdge::new((self.id.clone(), "edge"), word(cx, "mediaBar.resize"), px(size))
                .side(Side::Top)
                .limits(px(least), px(most))
                .reset(px(rest))
                .on_change(move |size, window, cx| resize(MediaChange::Size((*size).into()), window, cx))
        });
        let height = drawn_height(self.layout, size, width, bar.deck.face.is_some());
        div()
            .id(self.id)
            .role(Role::Group)
            .aria_label(word(cx, "mediaBar.nowPlaying"))
            .relative()
            .flex_none()
            .w_full()
            .h(px(height))
            .border_t_1()
            .border_color(t.color("border-strong"))
            .bg(t.color("sidebar"))
            .text_color(t.color("sidebar-foreground"))
            .child(ruler.absolute().inset_0())
            .child(container_query(move |room, window, cx| {
                Bar {
                    width: room.width.into(),
                    ..bar
                }
                .draw(window, cx)
            }))
            .children(edge)
            .children(screen)
    }
}

impl MediaBar {
    fn deck(
        &self,
        scrubbed: Option<(f64, Option<usize>)>,
        own: &gpui::Entity<Own>,
        ask: Told<MediaChange>,
        cx: &App,
    ) -> Deck {
        let (position, duration, starts) = (self.position, self.duration, &self.chapters);
        let chapter = chapter_index(starts, position);
        // on a chapter's timeline the slider spans the chapter, and its seconds are the chapter's own
        let measured = scrubbed.map_or(chapter, |(_, chapter)| chapter);
        let (from, to) = match measured.filter(|_| self.within_chapter) {
            Some(chapter) => chapter_span(starts, chapter, duration),
            None => (0.0, duration),
        };
        let by_chapter = !starts.is_empty() && !self.live;
        let seek_to = |to: f64| seek_point(to, duration).map(MediaChange::Seek);
        // the steps of the app, to the items around this one
        let before = self.steps.0.then_some(MediaChange::Previous);
        let next = self.steps.1.then_some(MediaChange::Next);
        let steps = match by_chapter {
            true => {
                let first = chapter.unwrap_or(0) == 0 && position < starts[0] + RESTART_AFTER;
                let start = seek_to(previous_chapter_start(starts, position));
                let after = next_chapter_start(starts, position).and_then(seek_to);
                Steps {
                    previous: before
                        .filter(|_| first)
                        .map_or((start, true), |item| (Some(item), false)),
                    next: after.map_or((next, next.is_none()), |chapter| (Some(chapter), true)),
                }
            }
            false => Steps {
                previous: (before, false),
                next: (next, false),
            },
        };
        let number = match by_chapter {
            true => chapter.map(|chapter| (chapter + 1, Some(starts.len()))),
            false => self.number,
        };
        let seek = ask.clone();
        let own = own.clone();
        Deck {
            id: (self.id.clone(), "bar").into(),
            title: self.title.clone(),
            subtitle: self.subtitle.clone(),
            links: self.links.clone(),
            artist: self.artist.clone(),
            album: self.album.clone(),
            year: self.year.clone(),
            place: number.map(|(number, count)| place(by_chapter, number, count, cx)),
            artwork: self.artwork.clone(),
            playing: self.playing,
            at: scrubbed.map_or(position - from, |(at, _)| at),
            duration: to - from,
            loaded: self
                .loaded
                .iter()
                .map(|(start, end)| (start.max(from) - from, end.min(to) - from))
                .filter(|(start, end)| end > start)
                .collect(),
            waveform: waveform_span(&self.waveform, duration, from, to).into(),
            live: self.live,
            level: if self.muted { 0.0 } else { self.volume },
            muted: self.muted,
            steps,
            skip: self.skip,
            rate: self.rate,
            rates: self.rates.clone().into(),
            shuffle: self.shuffle,
            repeat: self.repeat,
            extra: self.extra.clone(),
            face: self.face.clone(),
            ask,
            seek: Rc::new(move |at, window, cx| seek(MediaChange::Seek(from + at), window, cx)),
            scrub: Rc::new(move |at, _, cx| {
                own.update(cx, |own, cx| {
                    own.scrub = at.map(|at| (at, measured));
                    cx.notify();
                })
            }),
        }
    }
}

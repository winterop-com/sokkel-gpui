//! The data for every layout of the player: the current item, its position, and each control.

use std::rc::Rc;

use gpui::{AnyElement, App, Div, ElementId, Pixels, Role, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    IconButton, TextExt, TextRole, Tokens, Weight, focus, focus_outline, icons, phrase, probe, ring, row, tokens,
    tracked, word,
};

use super::MediaChange;
use super::growth::Tier;
use crate::artwork::Artwork;
use crate::controls::{
    Position, Scale, Told, Track, Volume, live_mark, play_button, position, rate_menu, skip_button, step_button, volume,
};
use crate::queue::RepeatMode;

pub(super) type Draw = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// What a press on the words of what plays does.
pub(super) type Go = Rc<dyn Fn(&mut Window, &mut App)>;

/// Previous and next: what a press asks for, if there is somewhere to go, and whether that is a chapter.
#[derive(Clone)]
pub(super) struct Steps {
    pub previous: (Option<MediaChange>, bool),
    pub next: (Option<MediaChange>, bool),
}

#[derive(Clone)]
pub(super) struct Deck {
    pub id: ElementId,
    pub title: SharedString,
    pub subtitle: Option<SharedString>,
    /// Where the title and the subtitle lead.
    pub links: (Option<Go>, Option<Go>),
    pub artist: Option<SharedString>,
    pub album: Option<SharedString>,
    pub year: Option<SharedString>,
    /// Such as "Track 13 of 16".
    pub place: Option<SharedString>,
    pub artwork: Option<Artwork>,
    pub playing: bool,
    /// Within the chapter on a chapter's timeline, as the length and the loaded stretches are.
    pub at: f64,
    pub duration: f64,
    pub loaded: Vec<(f64, f64)>,
    pub waveform: Rc<[f32]>,
    pub live: bool,
    pub level: f32,
    pub muted: bool,
    pub steps: Steps,
    /// The seconds the skip buttons go back and forward.
    pub skip: Option<(u32, u32)>,
    pub rate: Option<f64>,
    pub rates: Rc<[f64]>,
    pub shuffle: Option<bool>,
    pub repeat: Option<RepeatMode>,
    pub extra: Option<Draw>,
    pub face: Option<Draw>,
    pub ask: Told<MediaChange>,
    /// Told seconds of what the slider measures.
    pub seek: Told<f64>,
    pub scrub: Told<Option<f64>>,
}

fn joined(parts: [&Option<SharedString>; 3]) -> Option<SharedString> {
    let said: Vec<_> = parts.into_iter().flatten().map(|part| part.to_string()).collect();
    (!said.is_empty()).then(|| said.join(" \u{b7} ").into())
}

impl Deck {
    fn id(&self, piece: &'static str) -> ElementId {
        (self.id.clone(), piece).into()
    }

    fn asks(&self, change: MediaChange) -> Rc<dyn Fn(&mut Window, &mut App)> {
        let ask = self.ask.clone();
        Rc::new(move |window, cx| ask(change, window, cx))
    }

    /// Words of what plays, a link where they lead somewhere.
    fn linked(&self, piece: &'static str, words: SharedString, go: &Option<Go>) -> AnyElement {
        match go.clone() {
            Some(go) => Leading {
                id: self.id(piece),
                words,
                go,
            }
            .into_any_element(),
            None => words.into_any_element(),
        }
    }

    pub fn title(&self) -> AnyElement {
        self.linked("title", self.title.clone(), &self.links.0)
    }

    fn subtitle(&self) -> Option<AnyElement> {
        let subtitle = self.subtitle.clone()?;
        Some(self.linked("subtitle", subtitle, &self.links.1))
    }

    /// Who it is by, else its subtitle.
    pub fn by(&self) -> Option<AnyElement> {
        match self.artist.clone() {
            Some(artist) => Some(artist.into_any_element()),
            None => self.subtitle(),
        }
    }

    pub fn cover(&self, side: impl Into<Pixels>, radius: Pixels, t: &Tokens) -> Div {
        let side = side.into();
        let cover = div().flex_none().size(side).rounded(radius).bg(t.color("muted"));
        match &self.artwork {
            Some(artwork) => cover.child(artwork.clone().rounded(radius)),
            None => cover.child(
                row()
                    .size_full()
                    .justify_center()
                    .child(icons::MUSIC.size((side * 0.4).min(px(48.0))).ink(t.color("faint"))),
            ),
        }
    }

    /// The place, the album and the year, in the accent over a large title.
    pub fn eyebrow(&self, role: TextRole, t: &Tokens) -> Option<Div> {
        let words = joined([&self.place, &self.album, &self.year])?;
        let line = div()
            .min_w_0()
            .text_role(t, role)
            .weight(t, Weight::Medium)
            .text_color(t.color("primary-ink"))
            .child(tracked(words.to_uppercase(), 0.025));
        Some(line)
    }

    /// What plays, saying as much as the room allows.
    pub fn words(&self, tier: Tier, center: bool, t: &Tokens) -> Div {
        let quiet = t.color("muted-foreground");
        let line = |role| div().min_w_0().truncate().text_role(t, role);
        let words = div().min_w_0().when(center, |words| words.text_center());
        let title = self.title();
        match tier {
            Tier::Line => {
                let by = self
                    .by()
                    .map(|by| row().min_w_0().gap(px(4.0)).child("\u{b7}").child(by));
                words.child(
                    row()
                        .min_w_0()
                        .gap(px(6.0))
                        .when(center, |line| line.justify_center())
                        .child(line(TextRole::Sm).weight(t, Weight::Semibold).child(title))
                        .children(by.map(|by| line(TextRole::Sm).text_color(quiet).child(by))),
                )
            }
            Tier::Pair => {
                let under = self
                    .subtitle()
                    .or_else(|| joined([&self.artist, &self.album, &None]).map(IntoElement::into_any_element));
                words
                    .child(line(TextRole::DetailTitle).child(title))
                    .children(under.map(|under| line(TextRole::Xs).text_color(quiet).child(under)))
            }
            Tier::Liner | Tier::Poster => {
                let (large, small) = match tier {
                    Tier::Poster => (TextRole::Stat, TextRole::Base),
                    _ => (TextRole::Page, TextRole::Sm),
                };
                let eyebrow = self.eyebrow(TextRole::Xs, t);
                words
                    .children(eyebrow.map(|eyebrow| row().when(center, |e| e.justify_center()).child(eyebrow)))
                    .child(line(large).weight(t, Weight::Semibold).child(title))
                    .children(self.by().map(|by| line(small).text_color(quiet).child(by)))
            }
        }
    }

    /// Previous, play and next, between the skip buttons.
    pub fn transport(&self, scale: Scale, window: &mut Window, cx: &mut App) -> Div {
        let mut skip = |seconds: u32, back: bool| {
            let by = f64::from(seconds) * if back { -1.0 } else { 1.0 };
            let press = (!self.live).then(|| self.asks(MediaChange::Skip(by)));
            let id = self.id(if back { "skip-back" } else { "skip-forward" });
            skip_button(id, seconds, back, scale, press, window, cx).into_any_element()
        };
        let (back, forward) = match self.skip {
            Some((back, forward)) => (Some(skip(back, true)), Some(skip(forward, false))),
            None => (None, None),
        };
        let ink = tokens(window, cx).color("foreground");
        let step = |id, icon: sokkel_gpui::Icon, name: [&str; 2], (to, chapter): (Option<MediaChange>, bool)| {
            let label = word(cx, name[usize::from(chapter)]);
            let press = to.map(|to| self.asks(to));
            step_button(self.id(id), icon.filled(), label, scale, press).ink(ink)
        };
        let previous = ["mediaBar.previous", "mediaBar.previousChapter"];
        let next = ["mediaBar.next", "mediaBar.nextChapter"];
        row()
            .flex_none()
            .gap(px(if scale == Scale::Bar { 4.0 } else { 8.0 }))
            .children(back)
            .child(step("previous", icons::SKIP_BACK, previous, self.steps.previous))
            .child(play_button(
                self.id("play"),
                self.playing,
                [word(cx, "mediaBar.play"), word(cx, "mediaBar.pause")],
                scale,
                self.asks(MediaChange::Playing(!self.playing)),
            ))
            .child(step("next", icons::SKIP_FORWARD, next, self.steps.next))
            .children(forward)
    }

    pub fn shuffle(&self, scale: Scale, t: &Tokens, cx: &App) -> Option<IconButton> {
        let on = self.shuffle?;
        let press = Some(self.asks(MediaChange::Shuffle(!on)));
        let label = word(cx, "mediaBar.shuffle");
        Some(toggled(
            step_button(self.id("shuffle"), icons::SHUFFLE, label, scale, press),
            on,
            t,
        ))
    }

    pub fn repeat(&self, scale: Scale, t: &Tokens, cx: &App) -> Option<IconButton> {
        let mode = self.repeat?;
        let (icon, name) = match mode {
            RepeatMode::Off => (icons::REPEAT, "mediaBar.repeatOff"),
            RepeatMode::All => (icons::REPEAT, "mediaBar.repeatAll"),
            RepeatMode::One => (icons::REPEAT_1, "mediaBar.repeatOne"),
        };
        let press = Some(self.asks(MediaChange::Repeat(mode.next())));
        let button = step_button(self.id("repeat"), icon, word(cx, name), scale, press);
        Some(toggled(button, mode != RepeatMode::Off, t))
    }

    pub fn speed(&self, scale: Scale, window: &mut Window, cx: &mut App) -> Option<impl IntoElement + use<>> {
        let rate = self.rate.filter(|_| !self.live)?;
        let ask = self.ask.clone();
        let change: Told<f64> = Rc::new(move |rate, window, cx| ask(MediaChange::Rate(rate), window, cx));
        Some(rate_menu(
            self.id("speed"),
            rate,
            &self.rates,
            scale,
            change,
            window,
            cx,
        ))
    }

    pub fn volume(&self, compact: bool, window: &mut Window, cx: &mut App) -> Div {
        let (mute, change) = (self.ask.clone(), self.ask.clone());
        let how = Volume {
            level: self.level,
            muted: self.muted,
            compact,
            on_picture: false,
            mute: Some(Rc::new(move |muted, window, cx| {
                mute(MediaChange::Muted(muted), window, cx)
            })),
            change: Rc::new(move |level, window, cx| change(MediaChange::Volume(level), window, cx)),
        };
        volume(self.id("volume"), how, window, cx)
    }

    pub fn extras(&self, window: &mut Window, cx: &mut App) -> Option<Div> {
        let extra = self.extra.as_ref()?;
        Some(row().flex_none().gap(px(4.0)).child(extra(window, cx)))
    }

    fn position(&self, track: Track, large: bool, window: &mut Window, cx: &mut App) -> Div {
        if self.live {
            return live_mark(large, window, cx);
        }
        let how = Position {
            at: self.at,
            duration: self.duration,
            label: word(cx, "mediaBar.seek"),
            track,
            large,
            on_picture: false,
            seek: self.seek.clone(),
            scrub: self.scrub.clone(),
        };
        position(self.id("position"), how, window, cx)
    }

    /// The position as a thin slider.
    pub fn line(&self, window: &mut Window, cx: &mut App) -> Div {
        let loaded = self.loaded.clone();
        self.position(Track::Line { loaded }, false, window, cx)
    }

    /// The position along the waveform.
    pub fn wave(&self, height: f32, large: bool, window: &mut Window, cx: &mut App) -> Div {
        let levels = self.waveform.clone();
        self.position(
            Track::Wave {
                levels,
                height: px(height),
            },
            large,
            window,
            cx,
        )
    }

    /// The button that opens the view over the whole window.
    pub fn expand(&self, window: &mut Window, cx: &mut App) -> IconButton {
        let t = tokens(window, cx);
        let press = Some(self.asks(MediaChange::Fullscreen(true)));
        let label = word(cx, "mediaBar.fullscreen");
        step_button(self.id("expand"), icons::MAXIMIZE_2, label, Scale::Bar, press).ink(t.color("muted-foreground"))
    }
}

/// Words that are pressed, cut or wrapped as the line they stand in has it.
#[derive(IntoElement)]
struct Leading {
    id: ElementId,
    words: SharedString,
    go: Go,
}

impl RenderOnce for Leading {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let over = window.use_keyed_state((self.id.clone(), "over"), cx, |_, _| false);
        let own = focus(self.id.clone(), window, cx);
        let (go, underlined) = (self.go, *over.read(cx) || own.visible);
        let mut outline = focus_outline(&t);
        // the line around it cuts what is outside it
        outline.offset = -outline.width;
        div()
            .id(self.id)
            .role(Role::Link)
            .aria_label(self.words.clone())
            .relative()
            .min_w_0()
            .cursor_pointer()
            .track_focus(&own.handle.clone().tab_stop(true))
            .on_hover(move |now, _, cx| {
                over.update(cx, |over, cx| {
                    *over = *now;
                    cx.notify();
                })
            })
            .on_click(move |_, window, cx| go(window, cx))
            .when(underlined, |words| words.underline())
            .child(self.words.clone())
            .when(own.visible, |words| words.child(ring(outline, px(2.0), px(0.0))))
            .child(probe(self.words))
    }
}

fn toggled(button: IconButton, on: bool, t: &Tokens) -> IconButton {
    button
        .pressed(on)
        .ink(t.color(if on { "primary-ink" } else { "muted-foreground" }))
}

/// "Track 13 of 16", or a chapter's.
pub(super) fn place(chapter: bool, number: usize, count: Option<usize>, cx: &App) -> SharedString {
    let name = if chapter {
        "mediaBar.chapterOf"
    } else {
        "mediaBar.trackOf"
    };
    let mut args = vec![("number", number.into())];
    args.extend(count.map(|count| ("count", count.into())));
    phrase(cx, name, &args)
}

//! The words of what plays, following it: the line being sung in the middle of the box, a press on a
//! line seeking to it.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    App, ElementId, Entity, Hsla, Pixels, Role, ScrollHandle, SharedString, Window, canvas, container_query, div,
    linear_color_stop, linear_gradient, point, prelude::*, px, relative,
};
use sokkel_gpui::{PaintExt, TextExt, TextRole, Weight, col, focus, probe, row, scroll_state, scrollbar, tokens, word};

use crate::lrc::{LyricLine, ParsedLyrics, lyric_line_at, parse_lyrics};

/// How long following waits after the reader last scrolled.
const PAUSE: Duration = Duration::from_secs(4);
/// The width from which the lines are drawn larger, and the widest they run.
const LARGE_FROM: Pixels = px(768.0);
const WIDEST: Pixels = px(768.0);

type Seek = Rc<dyn Fn(&f64, &mut Window, &mut App)>;

/// Where lyrics come from: LRC or plain text, read once for as long as it stays the same, or lines
/// already read.
#[derive(Clone, Debug, PartialEq)]
pub enum LyricsSource {
    Text(SharedString),
    Read(Rc<ParsedLyrics>),
}

impl From<&str> for LyricsSource {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned().into())
    }
}

impl From<SharedString> for LyricsSource {
    fn from(text: SharedString) -> Self {
        Self::Text(text)
    }
}

impl From<ParsedLyrics> for LyricsSource {
    fn from(lyrics: ParsedLyrics) -> Self {
        Self::Read(Rc::new(lyrics))
    }
}

impl From<Rc<ParsedLyrics>> for LyricsSource {
    fn from(lyrics: Rc<ParsedLyrics>) -> Self {
        Self::Read(lyrics)
    }
}

/// Lyrics filling the box they are put in. Timed ones follow the position; untimed ones read as a
/// page from the top.
#[derive(IntoElement)]
pub struct Lyrics {
    id: ElementId,
    lyrics: LyricsSource,
    position: f64,
    follow: bool,
    ground: Option<Hsla>,
    seek: Option<Seek>,
}

impl Lyrics {
    pub fn new(id: impl Into<ElementId>, lyrics: impl Into<LyricsSource>) -> Self {
        Self {
            id: id.into(),
            lyrics: lyrics.into(),
            position: 0.0,
            follow: true,
            ground: None,
            seek: None,
        }
    }

    /// Seconds from the start of what plays.
    pub fn position(mut self, seconds: f64) -> Self {
        self.position = seconds;
        self
    }

    /// Whether the line being sung is kept in the middle.
    pub fn follow(mut self, follow: bool) -> Self {
        self.follow = follow;
        self
    }

    /// What the box stands on, which the lines fade into at its top and foot; the page without.
    pub fn ground(mut self, ground: Hsla) -> Self {
        self.ground = Some(ground);
        self
    }

    /// Makes each timed line a button that seeks to its start.
    pub fn on_seek(mut self, seek: impl Fn(&f64, &mut Window, &mut App) + 'static) -> Self {
        self.seek = Some(Rc::new(seek));
        self
    }
}

/// Where the scroller is on its way to.
#[derive(Default)]
struct Following {
    /// Drawn once before, so the next move glides.
    settled: bool,
    glide: Option<Glide>,
    /// The reader scrolled then.
    scrolled: Option<Instant>,
}

struct Glide {
    from: Pixels,
    to: Pixels,
    since: Instant,
}

impl Following {
    fn waits(&self, now: Instant) -> bool {
        self.scrolled.is_some_and(|at| now - at < PAUSE)
    }
}

/// Keeps the child numbered `line` in the middle of its scroller.
fn follower(state: Entity<Following>, scroll: ScrollHandle, line: usize, glide: Duration) -> impl IntoElement {
    canvas(
        move |_, window, cx| {
            let Some(at) = scroll.bounds_for_item(line) else { return };
            let room = scroll.bounds();
            let to = (room.center().y - at.center().y).clamp(-scroll.max_offset().y, px(0.0));
            let here = scroll.offset().y;
            let now = cx.background_executor().now();
            let still = cx.reduce_motion() || glide.is_zero();
            let moved = state.update(cx, |state, _| {
                if state.waits(now) {
                    state.glide = None;
                    return None;
                }
                if !std::mem::replace(&mut state.settled, true) || still {
                    return Some(to);
                }
                if (to - here).abs() < px(1.0) {
                    state.glide = None;
                    return None;
                }
                let glides = state.glide.as_ref().is_some_and(|glide| glide.to == to);
                if !glides {
                    state.glide = Some(Glide {
                        from: here,
                        to,
                        since: now,
                    });
                }
                let way = state.glide.as_ref()?;
                let share = ((now - way.since).as_secs_f32() / glide.as_secs_f32()).min(1.0);
                Some(way.from + (way.to - way.from) * (1.0 - (1.0 - share).powi(3)))
            });
            if let Some(y) = moved.filter(|y| *y != here) {
                scroll.set_offset(point(px(0.0), y));
                window.request_animation_frame();
            } else if state.read(cx).glide.is_some() {
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_0()
}

impl RenderOnce for Lyrics {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let name = word(cx, "lyrics.label");
        let frame = div()
            .id(self.id.clone())
            .role(Role::Region)
            .aria_label(name.clone())
            .relative()
            .size_full()
            .min_h(px(192.0));
        let lyrics = self.read(window, cx);
        if lyrics.lines.is_empty() {
            let none = row()
                .size_full()
                .justify_center()
                .px(px(24.0))
                .text_role(&t, TextRole::Sm)
                .text_color(t.color("muted-foreground"))
                .child(word(cx, "lyrics.none"));
            return frame.child(none);
        }
        let ground = self.ground.unwrap_or_else(|| t.color("background"));
        let timed = lyrics.timed;
        let fade = |top: bool| {
            let (from, to) = (
                linear_color_stop(ground, 0.0),
                linear_color_stop(ground.opacity(0.0), 1.0),
            );
            div()
                .absolute()
                .left_0()
                .right_0()
                .h(relative(0.15))
                .map(|f| if top { f.top_0() } else { f.bottom_0() })
                .bg(linear_gradient(if top { 180.0 } else { 0.0 }, from, to))
        };
        frame
            .child(container_query(move |room, window, cx| {
                self.body(&lyrics, room, window, cx)
            }))
            .when(timed, |f| f.child(fade(true)).child(fade(false)))
            .child(probe(name))
    }
}

impl Lyrics {
    fn read(&self, window: &mut Window, cx: &mut App) -> Rc<ParsedLyrics> {
        let text = match &self.lyrics {
            LyricsSource::Read(lyrics) => return lyrics.clone(),
            LyricsSource::Text(text) => text,
        };
        let id = (self.id.clone(), "read");
        let kept = window.use_keyed_state(id, cx, |_, _| (text.clone(), Rc::new(parse_lyrics(text))));
        if kept.read(cx).0 != *text {
            let lyrics = Rc::new(parse_lyrics(text));
            kept.update(cx, |kept, _| *kept = (text.clone(), lyrics));
        }
        kept.read(cx).1.clone()
    }

    fn body(
        self,
        lyrics: &ParsedLyrics,
        room: gpui::Size<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let scroll = scroll_state(self.id.clone(), window, cx);
        let state = window.use_keyed_state((self.id.clone(), "following"), cx, |_, _| Following::default());
        let large = room.width >= LARGE_FROM;
        let area = col()
            .id((self.id.clone(), "lines"))
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&scroll);
        let area = if lyrics.timed {
            let at = lyric_line_at(&lyrics.lines, self.position);
            let glide = t.duration("motion-base").mul_f32(2.0);
            let half = || div().flex_none().h(room.height / 2.0);
            let lines: Vec<_> = lyrics
                .lines
                .iter()
                .enumerate()
                .map(|(nth, line)| self.line(line, nth, at == Some(nth), large, &state, window, cx))
                .collect();
            let scrolled = state.clone();
            area.child(half())
                .children(lines)
                .child(half())
                .when(self.follow, |a| {
                    a.child(follower(state, scroll.clone(), at.unwrap_or(0) + 1, glide))
                })
                .on_scroll(move |_, _, cx| {
                    let now = cx.background_executor().now();
                    scrolled.update(cx, |state, _| state.scrolled = Some(now));
                })
        } else {
            let role = if large { TextRole::Page } else { TextRole::Base };
            let verses = lyrics.lines.split(|line| line.text.is_empty());
            let verses = verses.filter(|verse| !verse.is_empty()).map(|verse| {
                let lines = verse.iter().map(|line| div().child(line.text.clone()));
                col().children(lines.collect::<Vec<_>>())
            });
            let page = col()
                .flex_none()
                .w_full()
                .max_w(px(640.0))
                .mx_auto()
                .gap(px(24.0))
                .px(px(24.0))
                .py(px(32.0))
                .text_role(&t, role)
                .weight(&t, Weight::Regular)
                .line_height(relative(1.625))
                .text_color(t.color("foreground"))
                .children(verses.collect::<Vec<_>>());
            area.child(page)
        };
        div()
            .relative()
            .size_full()
            .child(area)
            .child(scrollbar((self.id, "bar"), &scroll, &t))
    }

    #[allow(clippy::too_many_arguments)]
    fn line(
        &self,
        LyricLine { text, time }: &LyricLine,
        nth: usize,
        sung: bool,
        large: bool,
        state: &Entity<Following>,
        window: &mut Window,
        cx: &mut App,
    ) -> gpui::AnyElement {
        if text.is_empty() {
            return div().flex_none().h(px(24.0)).into_any_element();
        }
        let t = tokens(window, cx);
        let id = ElementId::from((self.id.clone(), format!("line-{nth}")));
        let own = focus(id.clone(), window, cx);
        let press = self.seek.clone().zip(*time);
        let state = state.clone();
        let line = div()
            .id(id)
            .w_full()
            .py(px(6.0))
            .corner(&t, "control")
            .text_role(&t, if large { TextRole::Stat } else { TextRole::Page })
            .weight(&t, Weight::Semibold)
            .text_color(t.color(if sung { "foreground" } else { "faint" }))
            .child(text.clone())
            .when_some(press, |line, (seek, time)| {
                line.role(Role::Button)
                    .aria_label(text.clone())
                    .aria_selected(sung)
                    .track_focus(&own.handle.clone().tab_stop(true))
                    .when(own.visible, |line| line.bg(t.color("hover")))
                    .cursor_pointer()
                    .when(!sung, |line| {
                        line.hover(|line| line.text_color(t.color("muted-foreground")))
                    })
                    .on_click(move |_, window, cx| {
                        // a press follows again at once
                        state.update(cx, |state, _| state.scrolled = None);
                        seek(&time, window, cx);
                    })
                    .child(probe(text.clone()))
            });
        div()
            .flex_none()
            .w_full()
            .max_w(WIDEST)
            .mx_auto()
            .px(px(24.0))
            .child(line)
            .into_any_element()
    }
}

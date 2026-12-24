use std::rc::Rc;
use std::time::Duration;

use gpui::{AnyView, App, Context, Render, SharedString, Window, canvas, div, fill, point, prelude::*, px, size};
use sokkel_gpui::{IconButton, PaintExt, TextExt, TextRole, col, icons, row, tokens};
use sokkel_gpui_media::{
    Artwork, Lyrics, MediaBar, MediaBarLayout, MediaChange, RepeatMode, SleepTimer, SleepTimerMenu,
};

use crate::{Story, still};

const LRC: &str = "[ti:Low Tide]
[00:12.00]The water leaves the harbor wall
[00:17.50]And every boat lies down
[00:23.25]Low tide, low tide
[00:29.00]
[00:31.00]We wait beside the turning lamp
[00:36.00]For the long export to run
[00:42.00]And count the ropes from pier to pier
[00:47.00]Until the night is done
[00:53.00]Low tide, low tide";

const PAGE: &str = "The water leaves the harbor wall
And every boat lies down

We wait beside the turning lamp
For the long export to run";

const LENGTH: f64 = 252.0;

/// A loudness that rises and falls as a song's does.
fn waveform() -> Rc<[f32]> {
    let level = |nth: usize| {
        let x = nth as f32;
        let verse = 0.55 + 0.35 * (x * 0.021).sin();
        (verse * (0.55 + 0.45 * (x * 0.9).sin().abs()) * (0.7 + 0.3 * (x * 2.3).cos().abs())).clamp(0.05, 1.0)
    };
    (0..400).map(level).collect()
}

/// The sound as an app may draw it: columns rising from the foot.
fn spectrum(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let ink = tokens(window, cx).color("primary");
    canvas(
        |_, _, _| (),
        move |room, _, window, _| {
            let count = (f32::from(room.size.width) / 14.0) as usize;
            for nth in 0..count {
                let x = nth as f32 / count as f32;
                let level = (1.0 - x * 0.7) * (0.35 + 0.65 * (nth as f32 * 1.7).sin().abs());
                let tall = room.size.height * level;
                let at = point(room.left() + px(nth as f32 * 14.0), room.bottom() - tall);
                let column = gpui::Bounds::new(at, size(px(10.0), tall));
                window.paint_quad(fill(column, ink).corner_radii(px(2.0)));
            }
        },
    )
    .size_full()
}

/// The song the stories play.
fn song(id: &'static str) -> MediaBar {
    MediaBar::new(id, "Low Tide")
        .artist("Ada")
        .album("Tides")
        .year("2026")
        .number(3, 5)
        .artwork(Artwork::new("tides"))
        .playing(true)
        .position(88.0, LENGTH)
        .loaded([(0.0, 170.0)])
        .waveform(waveform())
        .volume(0.7)
        .steps(true, true)
        .shuffle(true)
        .repeat(RepeatMode::Off)
        .visualizer(spectrum)
        .lyrics(|window, cx| {
            let t = tokens(window, cx);
            Lyrics::new("words", LRC)
                .position(33.0)
                .ground(t.color("background"))
                .on_seek(|_, _, _| {})
        })
        .extra(|_, _| IconButton::new("queue", icons::LIST_MUSIC, "Queue"))
}

struct Player {
    build: fn() -> MediaBar,
    playing: bool,
    position: f64,
    volume: f32,
    muted: bool,
    shuffle: bool,
    repeat: RepeatMode,
}

impl Player {
    fn view(cx: &mut App, build: fn() -> MediaBar) -> AnyView {
        cx.new(|_| Self {
            build,
            playing: true,
            position: 88.0,
            volume: 0.7,
            muted: false,
            shuffle: true,
            repeat: RepeatMode::Off,
        })
        .into()
    }
}

impl Render for Player {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hear = cx.listener(|this, change: &MediaChange, _, cx| {
            match *change {
                MediaChange::Playing(playing) => this.playing = playing,
                MediaChange::Seek(to) => this.position = to,
                MediaChange::Skip(by) => this.position = (this.position + by).clamp(0.0, LENGTH),
                MediaChange::Volume(volume) => this.volume = volume,
                MediaChange::Muted(muted) => this.muted = muted,
                MediaChange::Shuffle(on) => this.shuffle = on,
                MediaChange::Repeat(mode) => this.repeat = mode,
                _ => {}
            }
            cx.notify();
        });
        let bar = (self.build)()
            .playing(self.playing)
            .position(self.position, LENGTH)
            .volume(self.volume)
            .muted(self.muted)
            .shuffle(self.shuffle)
            .repeat(self.repeat)
            .on_change(hear);
        col().size_full().justify_end().child(bar)
    }
}

fn kinds(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let chapters = [0.0, 412.0, 1180.0, 2260.0];
    let podcast = MediaBar::new("podcast", "Two harbors, one tide table")
        .subtitle("Episode 12 \u{b7} Grace and Linus")
        .artwork(Artwork::new("podcast"))
        .playing(true)
        .position(1475.0, 3120.0)
        .chapters(chapters)
        .skip(15, 30)
        .rate(1.25)
        .volume(0.3)
        .extra(|_, _| {
            SleepTimerMenu::new("sleep")
                .value(SleepTimer::Minutes(15))
                .remaining(754.0)
        });
    let live = MediaBar::new("live", "Harbor radio")
        .subtitle("Tide and weather")
        .playing(true)
        .live()
        .skip(15, 15)
        .muted(true);
    let ink = t.color("terminal-accent");
    let deck = MediaBar::new("deck", "Low Tide")
        .artwork(Artwork::new("tides"))
        .position(88.0, LENGTH)
        .steps(false, true)
        .face(move |window, cx| {
            let t = tokens(window, cx);
            row()
                .h(px(40.0))
                .px(px(12.0))
                .gap(px(12.0))
                .corner(&t, "control")
                .bg(t.color("terminal"))
                .text_color(ink)
                .code_role(&t, TextRole::Sm)
                .child("LOW TIDE")
                .child(div().flex_1())
                .child("01:28")
        });
    col().w_full().gap(px(16.0)).child(podcast).child(live).child(deck)
}

fn lyrics(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let panel = |words: Lyrics| {
        div()
            .flex_1()
            .min_w_0()
            .h(px(320.0))
            .corner(&t, "surface")
            .border_1()
            .border_color(t.color("border"))
            .child(words)
    };
    let timed = Lyrics::new("timed", LRC).position(33.0).on_seek(|_, _, _| {});
    row()
        .w_full()
        .gap(px(16.0))
        .child(panel(timed))
        .child(panel(Lyrics::new("page", PAGE)))
        .child(panel(Lyrics::new("none", "")))
}

struct Sung {
    position: f64,
}

impl Render for Sung {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let seek = cx.listener(|this, to: &f64, _, cx| {
            this.position = *to;
            cx.notify();
        });
        crate::page().child(Lyrics::new("sung", LRC).position(self.position).on_seek(seek))
    }
}

fn sleep_timers(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let timer = |id: &'static str, timer| SleepTimerMenu::new(SharedString::from(id)).value(timer).chapters(true);
    row()
        .size_full()
        .items_end()
        .gap(px(16.0))
        .child(timer("off", None))
        .child(timer("minutes", Some(SleepTimer::Minutes(30))).remaining(754.0))
        .child(timer("chapter", Some(SleepTimer::Chapter)))
}

fn grown(cx: &mut App, layout: MediaBarLayout) -> AnyView {
    let build: fn() -> MediaBar = match layout {
        MediaBarLayout::Rows => || song("rows").default_size(150.0),
        MediaBarLayout::Panel => || song("panel").layout(MediaBarLayout::Panel).default_size(220.0),
        MediaBarLayout::Stage => || song("stage").layout(MediaBarLayout::Stage).default_size(220.0),
    };
    Player::view(cx, build)
}

fn whole(cx: &mut App, layout: MediaBarLayout) -> AnyView {
    let build: fn() -> MediaBar = match layout {
        MediaBarLayout::Rows => || song("rows").fullscreen(true),
        MediaBarLayout::Panel => || song("panel").layout(MediaBarLayout::Panel).fullscreen(true),
        MediaBarLayout::Stage => || song("stage").layout(MediaBarLayout::Stage).fullscreen(true),
    };
    Player::view(cx, build)
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Lyrics", "looks", (860.0, 360.0), |_, cx| still(cx, lyrics)),
        Story::new("Lyrics", "following", (420.0, 280.0), |_, cx| {
            cx.new(|_| Sung { position: 13.0 }).into()
        })
        .light_only()
        .act("pressed", |s| {
            s.click("Low tide, low tide");
            s.advance(Duration::from_secs(1));
        }),
        Story::new("Sleep timer", "states", (340.0, 460.0), |_, cx| still(cx, sleep_timers))
            .act("open", |s| s.click("Sleep timer: 12:34 left")),
        Story::new("Media bar", "line", (1100.0, 180.0), |_, cx| {
            Player::view(cx, || song("line"))
        })
        .act("dragged taller", |s| {
            let edge = s.find("Resize the player").center();
            s.drag(edge, edge - point(px(0.0), px(24.0)));
        })
        .act("seeking", |s| {
            let bar = s.find("Seek");
            s.drag_and_hold(bar.center(), bar.center() + point(bar.size.width / 4.0, px(0.0)));
        }),
        Story::new("Media bar", "kinds", (1000.0, 280.0), |_, cx| still(cx, kinds)),
        Story::new("Media bar", "rows", (1100.0, 340.0), |_, cx| {
            grown(cx, MediaBarLayout::Rows)
        }),
        Story::new("Media bar", "panel", (1100.0, 460.0), |_, cx| {
            grown(cx, MediaBarLayout::Panel)
        }),
        Story::new("Media bar", "stage", (1100.0, 460.0), |_, cx| {
            grown(cx, MediaBarLayout::Stage)
        }),
        Story::new("Media bar", "phone", (375.0, 460.0), |_, cx| {
            Player::view(cx, || song("line"))
        })
        .phone()
        .act("whole", |s| s.click("Fullscreen")),
        Story::new("Media bar", "whole window, rows", (1360.0, 760.0), |_, cx| {
            whole(cx, MediaBarLayout::Rows)
        })
        .light_only(),
        Story::new("Media bar", "whole window, panel", (1100.0, 700.0), |_, cx| {
            whole(cx, MediaBarLayout::Panel)
        })
        .light_only()
        .act("lyrics", |s| s.click("Lyrics")),
        Story::new("Media bar", "whole window, stage", (1100.0, 760.0), |_, cx| {
            whole(cx, MediaBarLayout::Stage)
        })
        .light_only(),
    ]
}

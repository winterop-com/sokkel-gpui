use std::time::Duration;

use gpui::{AnyView, App, Context, Div, IntoElement, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{IconButton, Tokens, col, icons, row, tokens};
use sokkel_gpui_media::{
    CaptionChoice, CaptionStyle, CaptionTrack, DetectionOverlay, SpeakButton, SpeakPress, SpeakState, UpNext,
    VideoChange, VideoPicture, VideoPlayer, VideoQuality, VideoSoundTrack, VideoTrouble,
};

use super::street::{self, LENGTH};
use crate::{Stage, Story, page, still};

const TITLE: &str = "A Day at the Harbor Export Desk";

fn qualities() -> [VideoQuality; 3] {
    [
        VideoQuality::new("auto", "Auto").detail(SharedString::from("720p now")),
        VideoQuality::new("1080", "1080p").detail(SharedString::from("4.2 Mbit/s")),
        VideoQuality::new("720", "720p").detail(SharedString::from("1.8 Mbit/s")),
    ]
}

fn sound_tracks() -> [VideoSoundTrack; 3] {
    [
        VideoSoundTrack::new("en", "English").detail(SharedString::from("5.1")),
        VideoSoundTrack::new("nb", "Norwegian").detail(SharedString::from("Stereo")),
        VideoSoundTrack::new("commentary", "English").detail(SharedString::from("Commentary")),
    ]
}

/// The drawn street as a video that plays: no sound, a frame ten times a second.
struct Video {
    at: f64,
    started: bool,
    playing: bool,
    volume: f32,
    muted: bool,
    rate: f64,
    quality: SharedString,
    sound: SharedString,
    choice: CaptionChoice,
    style: CaptionStyle,
}

const FRAME: Duration = Duration::from_millis(100);

impl Video {
    fn view(cx: &mut App) -> AnyView {
        cx.new(|_| Self {
            at: 4.0,
            started: true,
            playing: false,
            volume: 0.7,
            muted: false,
            rate: 1.0,
            quality: "auto".into(),
            sound: "en".into(),
            choice: CaptionChoice::default(),
            style: CaptionStyle::default(),
        })
        .into()
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(FRAME).await;
                let on = this.update(cx, |this, cx| {
                    if this.playing {
                        this.at = (this.at + FRAME.as_secs_f64() * this.rate).min(LENGTH);
                        this.playing = this.at < LENGTH;
                        cx.notify();
                    }
                    this.playing
                });
                if !on.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    fn hear(&mut self, change: &VideoChange, _: &mut Window, cx: &mut Context<Self>) {
        match change.clone() {
            VideoChange::Playing(playing) => {
                if playing && !self.playing {
                    self.run(cx);
                    if self.at >= LENGTH {
                        self.at = 0.0;
                    }
                }
                (self.playing, self.started) = (playing, true);
            }
            VideoChange::Seek(at) => self.at = at,
            VideoChange::Volume(volume) => (self.volume, self.muted) = (volume, false),
            VideoChange::Muted(muted) => self.muted = muted,
            VideoChange::Rate(rate) => self.rate = rate,
            VideoChange::Quality(quality) => self.quality = quality,
            VideoChange::SoundTrack(sound) => self.sound = sound,
            VideoChange::Captions(choice) => self.choice = choice,
            VideoChange::CaptionStyle(style) => self.style = style,
            VideoChange::Fullscreen(_) | VideoChange::Retry => {}
        }
        cx.notify();
    }
}

impl Render for Video {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let theater = IconButton::new("theater", icons::RECTANGLE_HORIZONTAL, "Theater mode").on_picture();
        let player = VideoPlayer::new("video", VideoPicture::new("frame", street::frame(&t, self.at)))
            .title(TITLE)
            .started(self.started)
            .playing(self.playing)
            .position(self.at, LENGTH)
            .loaded([(0.0, 9.5)])
            .volume(self.volume)
            .muted(self.muted)
            .rate(self.rate)
            .qualities(qualities(), self.quality.clone())
            .sound_tracks(sound_tracks(), self.sound.clone())
            .captions(
                [CaptionTrack::new("English").language("en").first()],
                self.choice.clone(),
                self.style,
            )
            .cue(SharedString::from(
                "Most of them run by themselves. The rest want a person.",
            ))
            .actions(theater)
            .on_change(cx.listener(Self::hear));
        div()
            .size_full()
            .p(px(16.0))
            .bg(t.color("background"))
            .text_color(t.color("foreground"))
            .child(player)
    }
}

fn plain(id: &'static str, t: &Tokens) -> VideoPlayer {
    let overlay = DetectionOverlay::new(format!("{id}-seen"), &street::seen(), 4.0);
    let picture = VideoPicture::new(format!("{id}-frame"), street::frame(t, 4.0)).layer(overlay);
    VideoPlayer::new(id, picture)
        .title("South gate")
        .position(4.0, LENGTH)
        .on_change(|_, _, _| {})
}

fn pair(one: impl IntoElement, other: impl IntoElement) -> Div {
    row()
        .items_start()
        .gap(px(16.0))
        .child(div().flex_1().child(one))
        .child(div().flex_1().child(other))
}

fn states(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let next = UpNext::new("next", "Low Tide, Explained")
        .countdown(Duration::from_secs(8))
        .on_play(|_, _| {})
        .on_cancel(None, |_, _| {});
    col()
        .size_full()
        .p(px(16.0))
        .gap(px(16.0))
        .bg(t.color("background"))
        .child(pair(
            plain("first", &t),
            plain("live", &t).live().started(true).playing(true),
        ))
        .child(pair(
            plain("retrying", &t)
                .started(true)
                .playing(true)
                .trouble(VideoTrouble::Retrying),
            plain("failed", &t).started(true).trouble(VideoTrouble::Failed),
        ))
        .child(pair(
            plain("playing", &t).started(true).playing(true),
            plain("covered", &t).started(true).cover(next),
        ))
}

/// A video of a list, in a wide and in two narrow players, and a live feed of a list.
fn steps(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let sized = |width: f32, player: VideoPlayer| div().w(px(width)).child(player.started(true));
    let both = |player: VideoPlayer| player.on_previous(|_, _| {}).on_next(|_, _| {});
    page()
        .child(sized(560.0, both(plain("middle", &t))))
        .child(
            row()
                .items_start()
                .gap(px(16.0))
                .child(sized(320.0, plain("last", &t).on_previous(|_, _| {})))
                .child(sized(224.0, both(plain("small", &t)))),
        )
        .child(sized(560.0, plain("feeds", &t).live().playing(true).on_next(|_, _| {})))
}

/// A pane that is only the player.
fn fills(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    div().size_full().child(plain("fills", &t).started(true).fill())
}

fn speak(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let states = [
        ("idle", SpeakState::Idle),
        ("loading", SpeakState::Loading),
        ("playing", SpeakState::Playing),
        ("failed", SpeakState::Failed),
    ];
    let heard = |_: &SpeakPress, _: &mut Window, _: &mut App| {};
    let icons = states.map(|(id, state)| SpeakButton::new(id, state).on_press(heard));
    let named = states.map(|(id, state)| SpeakButton::new(format!("{id}-named"), state).labeled().on_press(heard));
    page()
        .child(row().gap(px(8.0)).children(icons))
        .child(row().gap(px(8.0)).children(named))
        .child(
            SpeakButton::new("own", SpeakState::Idle)
                .labeled()
                .speak("Hear the summary")
                .on_press(heard),
        )
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Video player", "paused", (872.0, 506.0), |_, cx| Video::view(cx))
            .light_only()
            .act("captions", |s: &mut Stage| s.click("Captions"))
            .act("sound", |s: &mut Stage| s.click("Sound track: English"))
            .act("whole", |s: &mut Stage| s.click("Fullscreen")),
        // no room for the title, and then for one line
        Story::new("Video player", "medium", (600.0, 380.0), |_, cx| Video::view(cx)).light_only(),
        Story::new("Video player", "medium finger", (520.0, 340.0), |_, cx| Video::view(cx))
            .phone()
            .light_only(),
        Story::new("Video player", "narrow", (390.0, 380.0), |_, cx| Video::view(cx))
            .light_only()
            .act("more", |s: &mut Stage| s.click("More")),
        Story::new("Video player", "states", (900.0, 800.0), |_, cx| still(cx, states)).light_only(),
        Story::new("Video player", "steps", (656.0, 936.0), |_, cx| still(cx, steps)).light_only(),
        Story::new("Video player", "fills", (480.0, 420.0), |_, cx| still(cx, fills)).light_only(),
        Story::new("Speak button", "kinds", (560.0, 200.0), |_, cx| still(cx, speak)),
    ]
}

//! A video with its controls along the bottom, captions, and the layers of the app. The app plays
//! the video: it gives the current frame and gets the requests of the viewer.

use std::rc::Rc;

use gpui::{
    Animation, AnimationExt as _, AnyElement, App, Div, ElementId, Entity, FocusHandle, KeyDownEvent, MouseButton,
    Pixels, Role, SharedString, Task, Window, container_query, div, prelude::*, px,
};
use sokkel_gpui::parts::pressable;
use sokkel_gpui::{
    Align, Button, CaptionChoice, CaptionStyle, CaptionTrack, Captions, CaptionsMenu, ControlSize, Focus, IconButton,
    Layer, Menu, MenuItem, PaintExt, Side, TextExt, TextRole, Tokens, Weight, chosen_caption_track, col, focus,
    focus_inside, focus_outline, held_focus, icons, innermost, over_window, ring, row, tokens, word,
};

use crate::controls::{
    MEDIA_RATES, Position, Scale, Told, Track, Volume, live_mark, play_button, position, rate_items, rate_menu,
    step_button, volume,
};
use crate::picture::{VideoPicture, foot_fade};

/// How far the arrow keys seek and the buttons beside play skip, in seconds, and how far the arrows
/// move the volume.
const SEEK_STEP: f64 = 5.0;
const SKIP: f64 = 10.0;
const VOLUME_STEP: f32 = 0.1;
/// How long the controls stay once the pointer rests while it plays.
const HIDE_AFTER: std::time::Duration = std::time::Duration::from_millis(2500);
/// The widths from which picture in picture's neighbors, one line of controls and the volume's
/// slider have room.
const ONE_LINE: Pixels = px(448.0);
/// The width from which the skips have room beside previous and next.
const WITH_SKIPS: Pixels = px(288.0);
const ROOMY: Pixels = px(512.0);
const WITH_VOLUME: Pixels = px(768.0);
/// The least of the title that is worth its room.
const LEAST_TITLE: Pixels = px(80.0);

/// One quality that the viewer can choose, such as Auto or 720p.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoQuality {
    pub value: SharedString,
    /// The text in the menu and on its button.
    pub label: SharedString,
    /// Muted words beside it in the menu, such as its bitrate or the current quality of Auto.
    pub detail: Option<SharedString>,
}

impl VideoQuality {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            detail: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<Option<SharedString>>) -> Self {
        self.detail = detail.into();
        self
    }
}

/// One sound track that the viewer can choose, such as the original sound, a dub or a commentary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoSoundTrack {
    pub value: SharedString,
    /// The text in the menu, such as English.
    pub label: SharedString,
    /// Muted words beside it in the menu, such as its channels.
    pub detail: Option<SharedString>,
}

impl VideoSoundTrack {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            detail: None,
        }
    }

    pub fn detail(mut self, detail: impl Into<Option<SharedString>>) -> Self {
        self.detail = detail.into();
        self
    }
}

/// The reason why a video does not play, shown on top of its picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoTrouble {
    /// The video stopped or failed, and the player tries again.
    Retrying,
    /// There are no more automatic tries. A button starts another try.
    Failed,
    /// The video cannot play here.
    Unsupported,
}

/// What a button of the app's own does.
type Press = Rc<dyn Fn(&mut Window, &mut App)>;

/// A request of the viewer to a [`VideoPlayer`].
#[derive(Clone, Debug, PartialEq)]
pub enum VideoChange {
    Playing(bool),
    /// The number of seconds from the start.
    Seek(f64),
    /// The volume, from 0 to 1.
    Volume(f32),
    Muted(bool),
    Rate(f64),
    /// The value of a quality.
    Quality(SharedString),
    /// The value of a sound track.
    SoundTrack(SharedString),
    Captions(CaptionChoice),
    CaptionStyle(CaptionStyle),
    /// Whether the video fills the window, or goes back to its place.
    Fullscreen(bool),
    /// Play the video again after [`VideoTrouble::Failed`].
    Retry,
}

/// Whether a player inside draws its controls: not in a tile of a [`crate::CameraWall`], which says
/// what it shows itself.
#[derive(Clone, Copy)]
pub(crate) struct PlayerControls(pub bool);

/// A video at sixteen by nine. It has its picture on a dark background, the captions on top of it,
/// and its controls along the bottom. The controls show while the video is paused, while the
/// pointer is on it, and while the viewer uses the keys. A press on the picture plays or pauses,
/// and a double press fills the window.
#[derive(IntoElement)]
pub struct VideoPlayer {
    id: ElementId,
    picture: Option<VideoPicture>,
    title: Option<SharedString>,
    playing: bool,
    started: bool,
    position: f64,
    duration: f64,
    loaded: Vec<(f64, f64)>,
    volume: f32,
    muted: bool,
    rate: Option<f64>,
    rates: Vec<f64>,
    qualities: Vec<VideoQuality>,
    quality: SharedString,
    sound_tracks: Vec<VideoSoundTrack>,
    sound_track: SharedString,
    tracks: Vec<CaptionTrack>,
    choice: CaptionChoice,
    caption_style: CaptionStyle,
    cue: SharedString,
    live: bool,
    trouble: Option<VideoTrouble>,
    overlay: Option<AnyElement>,
    cover: Option<AnyElement>,
    actions: Option<AnyElement>,
    previous: Option<Press>,
    next: Option<Press>,
    fullscreen: Option<bool>,
    fills: bool,
    in_place: bool,
    keys: bool,
    bare: bool,
    change: Option<Rc<dyn Fn(&VideoChange, &mut Window, &mut App)>>,
}

impl VideoPlayer {
    /// A player. The picture is the current frame, or the poster until the video plays, with the
    /// layers that move with it.
    pub fn new(id: impl Into<ElementId>, picture: VideoPicture) -> Self {
        Self {
            id: id.into(),
            picture: Some(picture),
            title: None,
            playing: false,
            started: false,
            position: 0.0,
            duration: 0.0,
            loaded: Vec::new(),
            volume: 1.0,
            muted: false,
            rate: None,
            rates: MEDIA_RATES.to_vec(),
            qualities: Vec::new(),
            quality: SharedString::default(),
            sound_tracks: Vec::new(),
            sound_track: SharedString::default(),
            tracks: Vec::new(),
            choice: CaptionChoice::default(),
            caption_style: CaptionStyle::default(),
            cue: SharedString::default(),
            live: false,
            trouble: None,
            overlay: None,
            cover: None,
            actions: None,
            previous: None,
            next: None,
            fullscreen: None,
            fills: false,
            in_place: false,
            keys: true,
            bare: false,
            change: None,
        }
    }

    /// The title of the video, at the start of the controls when there is room.
    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn playing(mut self, playing: bool) -> Self {
        self.playing = playing;
        self
    }

    /// Whether the video has started. Before that, a large button is on top of the picture in place
    /// of the controls.
    pub fn started(mut self, started: bool) -> Self {
        self.started = started;
        self
    }

    /// The position and the length, in seconds. A length of zero is not known yet.
    pub fn position(mut self, position: f64, duration: f64) -> Self {
        (self.position, self.duration) = (position, duration);
        self
    }

    /// The loaded ranges, in seconds.
    pub fn loaded(mut self, loaded: impl IntoIterator<Item = (f64, f64)>) -> Self {
        self.loaded = loaded.into_iter().collect();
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

    /// The speed, as a multiple of the normal speed. It adds a menu that changes it.
    pub fn rate(mut self, rate: f64) -> Self {
        self.rate = Some(rate);
        self
    }

    pub fn rates(mut self, rates: impl IntoIterator<Item = f64>) -> Self {
        self.rates = rates.into_iter().collect();
        self
    }

    /// The qualities to choose from, and the value of the current one.
    pub fn qualities(
        mut self,
        qualities: impl IntoIterator<Item = VideoQuality>,
        chosen: impl Into<SharedString>,
    ) -> Self {
        self.qualities = qualities.into_iter().collect();
        self.quality = chosen.into();
        self
    }

    /// The sound tracks to choose from, and the value of the current one. One track or none has no
    /// menu. The app plays the chosen track.
    pub fn sound_tracks(
        mut self,
        tracks: impl IntoIterator<Item = VideoSoundTrack>,
        chosen: impl Into<SharedString>,
    ) -> Self {
        self.sound_tracks = tracks.into_iter().collect();
        self.sound_track = chosen.into();
        self
    }

    /// The caption tracks, the choice of the viewer, and the look of the captions.
    pub fn captions(
        mut self,
        tracks: impl IntoIterator<Item = CaptionTrack>,
        choice: CaptionChoice,
        style: CaptionStyle,
    ) -> Self {
        self.tracks = tracks.into_iter().collect();
        (self.choice, self.caption_style) = (choice, style);
        self
    }

    /// The current words of the track that shows, from [`chosen_caption_track`].
    pub fn cue(mut self, words: impl Into<Option<SharedString>>) -> Self {
        self.cue = words.into().unwrap_or_default();
        self
    }

    /// Makes this a feed without a length, such as that of a camera. A mark is in place of the
    /// position. After the feed starts, there is no pause, skip or seek, and the controls stay.
    pub fn live(mut self) -> Self {
        self.live = true;
        self
    }

    /// Whether the player has its control bar. The default is true. Without the bar, a layer can
    /// use the full picture, down to its bottom edge.
    pub fn controls(mut self, controls: bool) -> Self {
        self.bare = !controls;
        self
    }

    pub fn trouble(mut self, trouble: impl Into<Option<VideoTrouble>>) -> Self {
        self.trouble = trouble.into();
        self
    }

    /// Adds an element in the top corner of the picture, on top of everything, such as
    /// [`crate::VideoStatsOverlay`].
    pub fn overlay<E: IntoElement>(mut self, overlay: impl Into<Option<E>>) -> Self {
        self.overlay = overlay.into().map(IntoElement::into_any_element);
        self
    }

    /// Adds an element in the middle of the dim picture, such as [`crate::UpNext`]. While it shows,
    /// the controls, the keys and the press on the picture do not work.
    pub fn cover<E: IntoElement>(mut self, cover: impl Into<Option<E>>) -> Self {
        self.cover = cover.into().map(IntoElement::into_any_element);
        self
    }

    /// The app's own buttons before the last one, when there is room, such as theater mode. Use an
    /// [`IconButton`] with [`IconButton::on_picture`].
    pub fn actions(mut self, actions: impl IntoElement) -> Self {
        self.actions = Some(actions.into_any_element());
        self
    }

    /// Plays the video before this one. This or [`VideoPlayer::on_next`] adds the buttons for the previous
    /// and the next video beside play, also in a narrow player and on a live feed. The button without a
    /// handler is disabled. A player narrower than 288 then has no skips.
    pub fn on_previous(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.previous = Some(Rc::new(press));
        self
    }

    /// Plays the video after this one. See [`VideoPlayer::on_previous`].
    pub fn on_next(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.next = Some(Rc::new(press));
        self
    }

    /// Whether the player has the buttons for the previous and the next video.
    fn has_steps(&self) -> bool {
        self.previous.is_some() || self.next.is_some()
    }

    /// Whether the video fills the window, when the app controls it. Without it, the player
    /// controls this itself.
    pub fn fullscreen(mut self, open: bool) -> Self {
        self.fullscreen = Some(open);
        self
    }

    /// Makes the player as large as its box, which must have a size, with square corners. This is
    /// for a window or a pane that is only the player. Without it, the player is as wide as its
    /// container, at sixteen by nine. Full screen is separate from this.
    pub fn fill(mut self) -> Self {
        self.fills = true;
        self
    }

    /// Keeps the player in its place while it is in full screen. Without this, it goes over the window.
    /// This is for an app whose window is only the player, with [`VideoPlayer::fill`], and which makes
    /// the window itself full screen. Nothing is then over the app, so its own layers and its
    /// `on_drop` continue to work. The button, Escape and the double press still ask to leave.
    pub fn in_place(mut self) -> Self {
        self.in_place = true;
        self
    }

    /// Whether the player uses the keys while it has the focus: Space or K, the arrows, M and F.
    /// When it is off, use the app's own shortcuts.
    pub fn keys(mut self, keys: bool) -> Self {
        self.keys = keys;
        self
    }

    /// Called with every request of the viewer.
    pub fn on_change(mut self, change: impl Fn(&VideoChange, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(change));
        self
    }
}

/// What the player keeps for itself.
#[derive(Default)]
struct Own {
    fullscreen: bool,
    /// The pointer moved, or a key was pressed, a moment ago.
    active: bool,
    /// The pointer is on the controls.
    held: bool,
    menu: bool,
    /// The second under a dragging pointer.
    scrub: Option<f64>,
    /// Whether the controls showed when last drawn, and how often that turned.
    shown: Option<bool>,
    turns: usize,
    /// The height of the line of buttons, as last drawn.
    line: Pixels,
    rest: Option<Task<()>>,
    /// Its focus over the window, while it is there and will give the keyboard back to its place.
    screen: Option<FocusHandle>,
}

impl Own {
    fn set(&mut self, change: impl FnOnce(&mut Self), cx: &mut Context<Self>) {
        change(self);
        cx.notify();
    }

    /// Shows the controls for a while.
    fn reveal(&mut self, cx: &mut Context<Self>) {
        let wait = cx.background_executor().timer(HIDE_AFTER);
        self.rest = Some(cx.spawn(async move |own, cx| {
            wait.await;
            own.update(cx, |own, cx| own.set(|own| own.active = false, cx)).ok();
        }));
        if !self.active {
            self.set(|own| own.active = true, cx);
        }
    }
}

type Ask = Told<VideoChange>;

/// Whether the controls show: they rest while it plays unmoved, and before it first plays, when the
/// large button stands alone; a live feed keeps them once it runs.
fn shows(live: bool, playing: bool, started: bool, touched: bool) -> bool {
    touched || if live { started } else { started && !playing }
}

impl RenderOnce for VideoPlayer {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        self.bare |= innermost::<PlayerControls>(cx).is_some_and(|controls| !controls.0);
        let own = window.use_keyed_state((self.id.clone(), "own"), cx, |_, _| Own::default());
        let open = self.fullscreen.unwrap_or(own.read(cx).fullscreen);
        let heard = self.change.take();
        let held = own.clone();
        let ask: Ask = Rc::new(move |change, window, cx| {
            if let VideoChange::Fullscreen(open) = change {
                held.update(cx, |own, cx| own.set(|own| own.fullscreen = open, cx));
            }
            if let Some(heard) = &heard {
                heard(&change, window, cx);
            }
        });
        let place = col()
            .id(self.id.clone())
            .relative()
            .w_full()
            .bg(t.color("terminal"))
            .map(|place| match self.fills {
                true => place.h_full(),
                false => place.aspect_ratio(16.0 / 9.0).corner(&t, "surface"),
            });
        let id: ElementId = (self.id.clone(), "player").into();
        // read in each frame, also over the window: a focus that no frame reads is forgotten
        let here = focus(id.clone(), window, cx).handle;
        let screen = own.read(cx).screen.clone();
        if !open || self.in_place {
            if let Some(screen) = screen {
                own.update(cx, |own, _| own.screen = None);
                if screen.contains_focused(window, cx) {
                    window.focus(&here, cx);
                }
            }
            return place.child(self.player(id, open, own, ask, window, cx));
        }
        let back = screen.is_none() && (window.focused(cx).is_none() || here.contains_focused(window, cx));
        // its place keeps its room on the page while the player is over the window
        place.child(over_window(Layer::Dialog, move |_, window, cx| {
            let id: ElementId = (self.id.clone(), "whole").into();
            if back {
                let screen = held_focus((id.clone(), "screen"), window, cx);
                own.update(cx, |own, _| own.screen = Some(screen));
            }
            self.player(id, true, own, ask, window, cx)
        }))
    }
}

impl VideoPlayer {
    fn player(
        mut self,
        id: ElementId,
        whole: bool,
        own: Entity<Own>,
        ask: Ask,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let t = tokens(window, cx);
        let edge = whole || self.fills;
        // drawn over the window, and not in its place
        let over = whole && !self.in_place;
        let square = edge || self.picture.as_ref().is_some_and(VideoPicture::is_square);
        let radius = if square { px(0.0) } else { t.radius("surface") };
        let focus = match over {
            true => Focus::of(held_focus((id.clone(), "screen"), window, cx), window),
            false => focus(id.clone(), window, cx),
        };
        let kept = own.read(cx);
        let covered = self.cover.is_some();
        // the keyboard is on one of its controls
        let inside = window.last_input_was_keyboard()
            && !focus.handle.is_focused(window)
            && focus.handle.contains_focused(window, cx);
        let touched = kept.active || kept.held || kept.menu || inside;
        let bare = self.bare;
        let shown = !covered && !bare && shows(self.live, self.playing, self.started, touched);
        let turns = own.update(cx, |own, _| {
            if own.shown.is_some_and(|was| was != shown) {
                own.turns += 1;
            }
            own.shown = Some(shown);
            own.turns
        });
        let watched = self.live && self.started;
        let playing = self.playing;
        let toggle: Rc<dyn Fn(&mut Window, &mut App)> = {
            let ask = ask.clone();
            Rc::new(move |window, cx| ask(VideoChange::Playing(!playing), window, cx))
        };
        let press = {
            let (toggle, ask, own) = (toggle.clone(), ask.clone(), own.clone());
            move |event: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                match watched {
                    true => own.update(cx, |own, cx| own.reveal(cx)),
                    false => toggle(window, cx),
                }
                if event.click_count() == 2 {
                    ask(VideoChange::Fullscreen(!whole), window, cx);
                }
            }
        };
        let picture = div()
            .id("picture")
            .absolute()
            .inset_0()
            .when(!covered, |b| b.on_click(press))
            .children(self.picture.take().map(|picture| picture.square(edge).fill()));
        let said = (!self.cue.is_empty() && chosen_caption_track(&self.tracks, &self.choice).is_some()).then(|| {
            let (cue, style) = (self.cue.clone(), self.caption_style);
            let second = second_line(own.read(cx).line);
            div().absolute().inset_0().child(container_query(move |room, _, _| {
                let foot = if shown {
                    px(64.0) + second
                } else {
                    (room.width * 0.025).max(px(16.0))
                };
                Captions::new(cue.clone()).style(style).foot(foot).widest(0.85)
            }))
        });
        let first = !covered && self.trouble.is_none() && !self.started && !playing && !shown;
        let first = first.then(|| first_play((id.clone(), "first"), toggle.clone(), &t, window, cx));
        let trouble = self.trouble.map(|trouble| said_over(trouble, ask.clone(), &t, cx));
        let keys = self
            .keys
            .then(|| self.key_press(whole, focus.handle.clone(), own.clone(), ask.clone()));
        let title = self.title.clone();
        let (cover, overlay) = (self.cover.take(), self.overlay.take());
        let controls = Controls {
            id: (id.clone(), "controls").into(),
            player: self,
            whole,
            radius,
            own: own.clone(),
            ask: ask.clone(),
        };
        let bar = (!covered && !bare).then(|| {
            // hidden it is drawn on, so that a menu keeps its button
            let bar = div()
                .absolute()
                .inset_0()
                .opacity(if shown { 1.0 } else { 0.0 })
                .child(container_query(move |room, window, cx| {
                    col()
                        .size_full()
                        .justify_end()
                        .child(controls.draw(room.width, window, cx))
                }));
            if turns == 0 || cx.reduce_motion() {
                return bar.into_any_element();
            }
            let fade = Animation::new(t.duration("motion-base"));
            bar.with_animation((id.clone(), format!("fade-{turns}")), fade, move |bar, share| {
                bar.opacity(if shown { share } else { 1.0 - share })
            })
            .into_any_element()
        });
        let pad = move |room: Pixels| if room >= ROOMY { px(12.0) } else { px(8.0) };
        let cover = cover.map(|cover| {
            col()
                .id("cover")
                .absolute()
                .inset_0()
                .overflow_y_scroll()
                .items_center()
                .p(px(8.0))
                .bg(t.color_at("terminal", 0.75))
                .child(div().my_auto().w_full().flex().justify_center().child(cover))
        });
        let overlay = overlay.map(|overlay| {
            div().absolute().inset_0().child(container_query(move |room, _, _| {
                row().items_start().p(pad(room.width)).child(
                    div()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(overlay),
                )
            }))
        });
        let room = window.viewport_size();
        let (moved, left, escape) = (own.clone(), own, ask);
        let player = div()
            .id(id.clone())
            .role(Role::Group)
            .when_some(title, |b, title| b.aria_label(title))
            .key_context("VideoPlayer")
            .track_focus(&focus.handle.clone().tab_stop(true))
            .relative()
            .map(|b| match over {
                true => b.occlude().w(room.width).h(room.height),
                false => b.size_full(),
            })
            .overflow_hidden()
            .rounded(radius)
            .bg(t.color("terminal"))
            .text_color(t.color("terminal-foreground"))
            .on_mouse_move(move |_, _, cx| moved.update(cx, |own, cx| own.reveal(cx)))
            .on_hover(move |over, _, cx| {
                if !over {
                    left.update(cx, |own, cx| own.set(|own| own.active = false, cx));
                }
            })
            .on_key_down(move |event, window, cx| {
                if whole && event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    escape(VideoChange::Fullscreen(false), window, cx);
                } else if let Some(keys) = keys.as_ref().filter(|_| !covered) {
                    keys(event, window, cx);
                }
            })
            .child(picture)
            .children(said)
            .children(trouble)
            .children(bar)
            .children(cover)
            .children(overlay)
            .children(first)
            .when(focus.visible, |b| b.child(ring(focus_outline(&t), radius, px(0.0))));
        match over {
            true => focus_inside((id, "inside"), &focus.handle, player).into_any_element(),
            false => player.into_any_element(),
        }
    }

    /// What its keys ask for. A slider in it keeps the arrows, and a button in it Space.
    fn key_press(
        &self,
        whole: bool,
        head: FocusHandle,
        own: Entity<Own>,
        ask: Ask,
    ) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static {
        let (playing, watched, live) = (self.playing, self.live && self.started, self.live);
        let (at, duration) = (self.position, self.duration);
        let (level, muted) = (self.volume, self.muted);
        move |event, window, cx| {
            if event.keystroke.modifiers.modified() {
                return;
            }
            let seek = |by: f64| VideoChange::Seek(within(at + by, duration));
            let louder = |by: f32| VideoChange::Volume((level + by).clamp(0.0, 1.0));
            let change = match event.keystroke.key.as_str() {
                "space" if !head.is_focused(window) => return,
                "space" | "k" if !watched => VideoChange::Playing(!playing),
                "left" if !live => seek(-SEEK_STEP),
                "right" if !live => seek(SEEK_STEP),
                "up" => louder(VOLUME_STEP),
                "down" => louder(-VOLUME_STEP),
                "f" => VideoChange::Fullscreen(!whole),
                "m" => VideoChange::Muted(!muted),
                _ => return,
            };
            cx.stop_propagation();
            own.update(cx, |own, cx| own.reveal(cx));
            let heard = muted && matches!(change, VideoChange::Volume(level) if level > 0.0);
            ask(change, window, cx);
            if heard {
                ask(VideoChange::Muted(false), window, cx);
            }
        }
    }
}

/// The large button a video that has not played yet waits with.
fn first_play(
    id: impl Into<ElementId>,
    toggle: Rc<dyn Fn(&mut Window, &mut App)>,
    t: &Tokens,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let (button, focus) = pressable(id, word(cx, "videoPlayer.play"), window, cx);
    let (radius, ground) = (t.radius("surface"), t.color("terminal"));
    let button = button
        .flex()
        .items_center()
        .justify_center()
        .size(px(56.0))
        .rounded(radius)
        .bg(ground.opacity(0.7))
        .hover(move |b| b.bg(ground.opacity(0.85)))
        .elevation(t, "pop")
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            toggle(window, cx)
        })
        .child(icons::PLAY.filled().size(px(24.0)))
        .when(focus.visible, |b| b.child(ring(focus_outline(t), radius, px(0.0))));
    over_middle(button)
}

fn over_middle(child: impl IntoElement) -> Div {
    row().absolute().inset_0().justify_center().child(child)
}

/// What is wrong, in the middle of the picture.
fn said_over(trouble: VideoTrouble, ask: Ask, t: &Tokens, cx: &App) -> Div {
    let said = |name: &str| word(cx, &format!("videoPlayer.{name}"));
    let body = match trouble {
        VideoTrouble::Retrying => row()
            .gap(px(8.0))
            .child(sokkel_gpui::spinner("retrying", px(16.0)))
            .child(said("retrying")),
        VideoTrouble::Unsupported => row().child(said("unsupported")),
        VideoTrouble::Failed => col().items_center().gap(px(8.0)).child(said("failed")).child(
            Button::new("retry", said("retry"))
                .icon(icons::REFRESH_CW)
                .ghost()
                .on_picture()
                .size(ControlSize::Sm)
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    ask(VideoChange::Retry, window, cx)
                }),
        ),
    };
    let panel = body
        .max_w_full()
        .px(px(16.0))
        .py(px(12.0))
        .corner(t, "surface")
        .bg(t.color_at("terminal", 0.75))
        .elevation(t, "pop")
        .text_center()
        .text_role(t, TextRole::Body);
    over_middle(panel).p(px(16.0))
}

/// The position and the buttons along the picture's foot.
struct Controls {
    id: ElementId,
    player: VideoPlayer,
    whole: bool,
    /// The corners of the player.
    radius: Pixels,
    own: Entity<Own>,
    ask: Ask,
}

impl Controls {
    fn part(&self, name: &'static str) -> ElementId {
        (self.id.clone(), name).into()
    }

    fn asks<T: 'static>(&self, change: impl Fn(T) -> VideoChange + 'static) -> Told<T> {
        let ask = self.ask.clone();
        Rc::new(move |value, window, cx| ask(change(value), window, cx))
    }

    /// Keeps the controls up while a menu of theirs is open.
    fn menu_opens(&self) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
        let own = self.own.clone();
        move |open, _, cx| {
            let open = *open;
            own.update(cx, |own, cx| own.set(|own| own.menu = open, cx))
        }
    }

    fn draw(mut self, room: Pixels, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let one_line = room >= ONE_LINE;
        let live = self.player.live;
        let at = self.own.read(cx).scrub.unwrap_or(self.player.position);
        let position = (!live).then(|| self.position(at, window, cx));
        // a title without room for a few letters wraps out of sight
        let start = row()
            .min_w_0()
            .h(px(24.0))
            .flex_wrap()
            .overflow_hidden()
            .child(div().h_full())
            .when(live, |b| {
                let mark = live_mark(false, window, cx).flex_none().px(px(6.0));
                b.child(mark)
            })
            .when_some(self.player.title.clone().filter(|_| one_line), |b, title| {
                let title = div()
                    .flex_1()
                    .min_w(LEAST_TITLE)
                    .truncate()
                    .px(px(6.0))
                    .text_role(&t, TextRole::Body)
                    .weight(&t, Weight::Medium)
                    .child(title);
                b.child(title)
            });
        let steps = (!live || self.player.has_steps()).then(|| self.steps(at, room, cx));
        let end = self.end(room, window, cx);
        // the steps are in the middle while both sides have room, then the title gives way, and at last the
        // rest goes to a second line
        let line = row()
            .flex_wrap()
            .gap_x(px(8.0))
            .gap_y(px(2.0))
            .map(|line| match one_line {
                true => line
                    .child(start.flex_1())
                    .children(steps)
                    .child(end.flex_1().justify_end()),
                false => line
                    .justify_between()
                    .when(live, |line| line.child(start))
                    .children(steps)
                    .child(end.ml_auto()),
            });
        let own = self.own.clone();
        // the captions stay above the buttons
        let ruler = gpui::canvas(
            move |bounds, window, cx| {
                let line = bounds.size.height;
                if own.read(cx).line != line {
                    let own = own.clone();
                    window.defer(cx, move |_, cx| {
                        own.update(cx, |own, cx| own.set(|own| own.line = line, cx))
                    });
                }
            },
            |_, _, _, _| {},
        );
        let line = line.relative().child(ruler.absolute().inset_0());
        let own = self.own.clone();
        div()
            .id(self.id)
            .relative()
            .px(if room >= ROOMY { px(12.0) } else { px(8.0) })
            .pt(px(40.0))
            .pb(px(6.0))
            // a press between the buttons is not one on the picture
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_hover(move |over, _, cx| {
                let over = *over;
                own.update(cx, |own, cx| own.set(|own| own.held = over, cx))
            })
            .child(foot_fade(t.color_at("terminal", 0.9), self.radius))
            .child(col().relative().children(position).child(line))
    }

    fn position(&self, at: f64, window: &mut Window, cx: &mut App) -> Div {
        let own = self.own.clone();
        let how = Position {
            at,
            duration: self.player.duration,
            label: word(cx, "mediaBar.seek"),
            track: Track::Line {
                loaded: self.player.loaded.clone(),
            },
            large: false,
            on_picture: true,
            seek: self.asks(VideoChange::Seek),
            scrub: Rc::new(move |at, _, cx| own.update(cx, |own, cx| own.set(|own| own.scrub = at, cx))),
        };
        position(self.part("position"), how, window, cx).px(px(4.0))
    }

    /// Play, the app's steps beside it, and the skips on the two sides. A live feed has only the app's steps.
    fn steps(&self, at: f64, room: Pixels, cx: &App) -> Div {
        let (duration, live) = (self.player.duration, self.player.live);
        let has_steps = self.player.has_steps();
        let skips = !live && (!has_steps || room >= WITH_SKIPS);
        let step = |name: &'static str, icon: sokkel_gpui::Icon, press: &Option<Press>| {
            let label = word(cx, &format!("videoPlayer.{name}"));
            has_steps.then(|| step_button(self.part(name), icon.filled(), label, Scale::Picture, press.clone()))
        };
        let previous = step("previous", icons::SKIP_BACK, &self.player.previous);
        let next = step("next", icons::SKIP_FORWARD, &self.player.next);
        let skip = |name: &'static str, icon, by: f64| {
            let ask = self.ask.clone();
            let to = within(at + by, duration);
            let press: Press = Rc::new(move |window, cx| ask(VideoChange::Seek(to), window, cx));
            let label = word(cx, &format!("videoPlayer.{name}"));
            step_button(self.part(name), icon, label, Scale::Picture, Some(press))
        };
        let (ask, playing) = (self.ask.clone(), self.player.playing);
        let toggle = Rc::new(move |window: &mut Window, cx: &mut App| ask(VideoChange::Playing(!playing), window, cx));
        row()
            .flex_none()
            .gap(px(6.0))
            .children(skips.then(|| skip("back", icons::ROTATE_CCW, -SKIP)))
            .children(previous)
            .children((!live).then(|| {
                let names = [word(cx, "mediaBar.play"), word(cx, "mediaBar.pause")];
                play_button(self.part("play"), playing, names, Scale::Picture, toggle)
            }))
            .children(next)
            .children(skips.then(|| skip("forward", icons::ROTATE_CW, SKIP)))
    }

    /// The volume, the captions, the sound track, the speed, the quality, the app's own buttons and the whole window.
    fn end(&mut self, room: Pixels, window: &mut Window, cx: &mut App) -> Div {
        let one_line = room >= ONE_LINE;
        let sound = Volume {
            level: if self.player.muted { 0.0 } else { self.player.volume },
            muted: self.player.muted,
            compact: room < WITH_VOLUME,
            on_picture: true,
            mute: Some(self.asks(VideoChange::Muted)),
            change: self.asks(VideoChange::Volume),
        };
        let sound = volume(self.part("volume"), sound, window, cx);
        let captions = (!self.player.tracks.is_empty()).then(|| {
            let (choose, restyle) = (self.ask.clone(), self.ask.clone());
            CaptionsMenu::new(self.part("captions"), std::mem::take(&mut self.player.tracks))
                .choice(self.player.choice.clone())
                .style(self.player.caption_style)
                .on_choose(move |choice, window, cx| choose(VideoChange::Captions(choice.clone()), window, cx))
                .on_style(move |style, window, cx| restyle(VideoChange::CaptionStyle(*style), window, cx))
                .on_open_change(self.menu_opens())
        });
        let whole = self.whole;
        let (icon, name) = match whole {
            true => (icons::MINIMIZE, "videoPlayer.exitFullscreen"),
            false => (icons::MAXIMIZE, "videoPlayer.fullscreen"),
        };
        let ask = self.ask.clone();
        let fill = IconButton::new(self.part("fullscreen"), icon, word(cx, name))
            .size(ControlSize::Md)
            .on_picture()
            .on_click(move |_, window, cx| ask(VideoChange::Fullscreen(!whole), window, cx));
        row()
            .flex_none()
            .gap(px(2.0))
            .child(sound)
            .children(captions)
            .children(self.choices(one_line, window, cx))
            .children(self.player.actions.take().filter(|_| one_line))
            .child(fill)
    }

    /// The sound track, the speed and the quality, each in a menu of its own or all in one where there is no room.
    fn choices(&self, one_line: bool, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        let player = &self.player;
        let rate = player.rate.filter(|_| player.rates.len() > 1 && !player.live);
        let chosen = player.qualities.iter().find(|one| one.value == player.quality);
        let chosen = chosen
            .or(player.qualities.first())
            .filter(|_| player.qualities.len() > 1);
        let change = self.asks(VideoChange::Rate);
        let qualities = || {
            player.qualities.iter().map(|one| {
                let (value, ask) = (one.value.clone(), self.ask.clone());
                let on = Some(one) == chosen;
                MenuItem::radio(one.label.clone(), on, move |_, window, cx| {
                    ask(VideoChange::Quality(value.clone()), window, cx)
                })
                .note(one.detail.clone())
                .closes()
            })
        };
        let tracks = &player.sound_tracks;
        let heard = tracks.iter().find(|one| one.value == player.sound_track);
        let heard = heard.or(tracks.first()).filter(|_| tracks.len() > 1);
        let sounds = || {
            tracks.iter().map(|one| {
                let (value, ask) = (one.value.clone(), self.ask.clone());
                MenuItem::radio(one.label.clone(), Some(one) == heard, move |_, window, cx| {
                    ask(VideoChange::SoundTrack(value.clone()), window, cx)
                })
                .note(one.detail.clone())
                .closes()
            })
        };
        let menu = |name: &'static str, items: Vec<MenuItem>, least: Pixels| {
            Menu::new(self.part(name), items)
                .side(Side::Top)
                .align(Align::End)
                .min_width(least)
                .on_open_change(self.menu_opens())
        };
        let said = |name: &str| word(cx, &format!("videoPlayer.{name}"));
        if one_line {
            let quality = chosen.map(|chosen| {
                let (id, label) = (self.part("quality-button"), chosen.label.clone());
                let name = format!("{}: {label}", said("quality"));
                menu("quality", qualities().collect(), px(96.0))
                    .trigger(move |menu, _, cx| {
                        Button::new(id, label)
                            .named(name)
                            .ghost()
                            .on_picture()
                            .menu(menu.is_open(cx))
                            .on_click(menu.toggles())
                    })
                    .into_any_element()
            });
            let sound = heard.map(|heard| {
                let id = self.part("sound-track-button");
                let name = format!("{}: {}", said("soundTrack"), heard.label);
                menu("sound-track", sounds().collect(), px(160.0))
                    .trigger(move |menu, _, cx| {
                        IconButton::new(id, icons::AUDIO_LINES, name)
                            .size(ControlSize::Md)
                            .on_picture()
                            .menu(menu.is_open(cx))
                            .on_click(menu.toggles())
                    })
                    .into_any_element()
            });
            let speed = rate.map(|rate| {
                rate_menu(
                    self.part("speed"),
                    rate,
                    &player.rates,
                    Scale::Picture,
                    change,
                    window,
                    cx,
                )
                .on_open_change(self.menu_opens())
                .into_any_element()
            });
            return sound.into_iter().chain(speed).chain(quality).collect();
        }
        let mut items = Vec::new();
        if let Some(rate) = rate {
            items.push(MenuItem::label(said("speed")));
            items.extend(rate_items(rate, &player.rates, &change, cx));
        }
        if chosen.is_some() {
            items.extend((!items.is_empty()).then_some(MenuItem::Separator));
            items.push(MenuItem::label(said("quality")));
            items.extend(qualities());
        }
        if heard.is_some() {
            items.extend((!items.is_empty()).then_some(MenuItem::Separator));
            items.push(MenuItem::label(said("soundTrack")));
            items.extend(sounds());
        }
        if items.is_empty() {
            return Vec::new();
        }
        let (id, name) = (self.part("more-button"), said("more"));
        let more = menu("more", items, px(160.0)).trigger(move |menu, _, cx| {
            IconButton::new(id, icons::ELLIPSIS, name)
                .size(ControlSize::Md)
                .on_picture()
                .menu(menu.is_open(cx))
                .on_click(menu.toggles())
        });
        vec![more.into_any_element()]
    }
}

/// How much taller a second line of buttons makes the controls. One line is never taller than 60.
fn second_line(tall: Pixels) -> Pixels {
    if tall > px(60.0) {
        (tall + px(2.0)) / 2.0
    } else {
        px(0.0)
    }
}

/// A second to go to, held inside the video once its length is known.
fn within(at: f64, duration: f64) -> f64 {
    let end = if duration > 0.0 { duration } else { f64::INFINITY };
    at.clamp(0.0, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_controls_rest_while_it_plays_and_stay_on_a_live_feed() {
        assert!(!shows(false, false, false, false), "the large button stands alone");
        assert!(shows(false, false, true, false));
        assert!(!shows(false, true, true, false));
        assert!(shows(false, true, true, true));
        assert!(shows(true, true, true, false));
        assert!(!shows(true, false, false, false));
    }

    #[test]
    fn a_seek_ends_inside_the_video() {
        assert_eq!(within(-4.0, 60.0), 0.0);
        assert_eq!(within(64.0, 60.0), 60.0);
        // its length is not known yet
        assert_eq!(within(64.0, 0.0), 64.0);
    }
}

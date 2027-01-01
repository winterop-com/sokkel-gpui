//! The controls of a player: play and the buttons beside it, the position, the speed and the
//! volume. The position is a slider or a waveform between its times.

use std::rc::Rc;

use gpui::{App, ElementId, Pixels, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    Align, AudioScrubber, Button, ControlSize, Icon, IconButton, MediaSlider, Menu, MenuItem, Side, TextExt, TextRole,
    Weight, dot, icons, locale, phrase, row, tokens, word,
};

use sokkel_gpui::numbers::format_percent;
use sokkel_gpui::seconds::{format_length, format_remaining};

/// How large a player's controls are drawn: in a bar, in a tall panel, on a screen of their own, or
/// over a video, where they are light on its dark whatever the page wears.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Scale {
    #[default]
    Bar,
    Panel,
    Screen,
    Picture,
}

impl Scale {
    fn step(self) -> ControlSize {
        match self {
            Self::Bar | Self::Picture => ControlSize::Sm,
            Self::Panel => ControlSize::Md,
            Self::Screen => ControlSize::Lg,
        }
    }

    fn play(self) -> ControlSize {
        if matches!(self, Self::Bar | Self::Picture) {
            ControlSize::Md
        } else {
            ControlSize::Lg
        }
    }
}

type Press = Rc<dyn Fn(&mut Window, &mut App)>;
pub(crate) type Told<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

/// A button beside play: previous, next, shuffle, repeat. Without a press it is there and shut.
pub(crate) fn step_button(
    id: impl Into<ElementId>,
    icon: Icon,
    label: SharedString,
    scale: Scale,
    press: Option<Press>,
) -> IconButton {
    let button = IconButton::new(id, icon, label)
        .size(scale.step())
        .when(scale == Scale::Picture, IconButton::on_picture);
    match press {
        Some(press) => button.on_click(move |_, window, cx| press(window, cx)),
        None => button.disabled(true),
    }
}

/// The one filled control. `names` are those of play and pause.
pub(crate) fn play_button(
    id: impl Into<ElementId>,
    playing: bool,
    names: [SharedString; 2],
    scale: Scale,
    press: Press,
) -> IconButton {
    let [play, pause] = names;
    let (icon, name) = match playing {
        true => (icons::PAUSE, pause),
        false => (icons::PLAY, play),
    };
    IconButton::new(id, icon.filled(), name)
        .variant(sokkel_gpui::ButtonVariant::Default)
        .size(scale.play())
        .when(scale == Scale::Picture, IconButton::on_picture)
        .on_click(move |_, window, cx| press(window, cx))
}

/// A turning arrow with the seconds it moves written inside.
pub(crate) fn skip_button(
    id: impl Into<ElementId>,
    seconds: u32,
    back: bool,
    scale: Scale,
    press: Option<Press>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let t = tokens(window, cx);
    let (icon, name) = match back {
        true => (icons::ROTATE_CCW, "mediaBar.skipBack"),
        false => (icons::ROTATE_CW, "mediaBar.skipForward"),
    };
    let label = phrase(cx, name, &[("seconds", (seconds as usize).into())]);
    let seen = if press.is_none() {
        t.number("disabled-opacity")
    } else {
        1.0
    };
    let (arrow, role) = match scale {
        Scale::Screen => (28.0, TextRole::Xs),
        _ => (24.0, TextRole::TwoXs),
    };
    div()
        .relative()
        .flex_none()
        // the arrow is larger than a button's icon, so it is drawn over one that is not seen
        .child(step_button(id, icon, label, scale, press).ink(gpui::transparent_black()))
        .child(
            row()
                .absolute()
                .inset_0()
                .justify_center()
                .opacity(seen)
                .child(icon.size(px(arrow))),
        )
        .child(
            row()
                .absolute()
                .inset_0()
                .justify_center()
                .pt(px(1.0))
                .text_role(&t, role)
                .weight(&t, Weight::Semibold)
                .tabular()
                .opacity(seen)
                .child(seconds.to_string()),
        )
}

/// How a position is drawn between its times.
pub(crate) enum Track {
    Line { loaded: Vec<(f64, f64)> },
    Wave { levels: Rc<[f32]>, height: Pixels },
}

pub(crate) struct Position {
    pub at: f64,
    pub duration: f64,
    /// The name of the slider.
    pub label: SharedString,
    pub track: Track,
    pub large: bool,
    pub on_picture: bool,
    pub seek: Told<f64>,
    pub scrub: Told<Option<f64>>,
}

/// The position between the time played and the time left.
pub(crate) fn position(id: impl Into<ElementId>, p: Position, window: &mut Window, cx: &mut App) -> gpui::Div {
    let t = tokens(window, cx);
    let Position {
        at,
        duration,
        label,
        on_picture,
        seek,
        scrub,
        ..
    } = p;
    let seek = move |to: &f64, window: &mut Window, cx: &mut App| seek(*to, window, cx);
    let scrub = move |to: &Option<f64>, window: &mut Window, cx: &mut App| scrub(*to, window, cx);
    let slider = match p.track {
        Track::Line { loaded } => MediaSlider::new(id, label)
            .value(at)
            .max(duration)
            .steps(5.0, 30.0)
            .loaded(loaded)
            .on_picture(on_picture)
            .written(move |at| format!("{} / {}", format_length(at), format_length(duration)))
            .on_change(seek)
            .on_scrub(scrub)
            .into_any_element(),
        Track::Wave { levels, height } => AudioScrubber::new(id, levels)
            .position(at)
            .duration(duration)
            .label(label)
            .height(height)
            .on_seek(seek)
            .on_scrub(scrub)
            .into_any_element(),
    };
    // by the length, so that the slider stays where it is while the time goes past an hour
    let hours = duration >= 3600.0;
    let (width, role, gap) = match p.large {
        true => (px(if hours { 80.0 } else { 56.0 }), TextRole::Sm, px(16.0)),
        false => (px(if hours { 68.0 } else { 44.0 }), TextRole::Xs, px(8.0)),
    };
    let time = |words: String| div().flex_none().w(width).whitespace_nowrap().child(words);
    let (ink, quiet) = match on_picture {
        true => ("terminal-foreground", "terminal-muted"),
        false => ("muted-foreground", "muted-foreground"),
    };
    row()
        .min_w_0()
        .gap(gap)
        .code_role(&t, role)
        .text_color(t.color(ink))
        .child(time(format_length(at)).text_right())
        .child(slider)
        .child(time(format_remaining(at, duration)).text_color(t.color(quiet)))
}

/// What stands where the position would on a live stream.
pub(crate) fn live_mark(large: bool, window: &mut Window, cx: &mut App) -> gpui::Div {
    let t = tokens(window, cx);
    row()
        .justify_center()
        .gap(px(6.0))
        .h(px(if large { 28.0 } else { 20.0 }))
        .text_role(&t, if large { TextRole::Label } else { TextRole::Badge })
        .child(dot(px(8.0), t.color("destructive")))
        .child(word(cx, "mediaBar.live"))
}

/// The default speeds of a player.
pub const MEDIA_RATES: [f64; 7] = [0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

/// A speed as its button and its menu say it.
fn rate_words(rate: f64, cx: &App) -> SharedString {
    phrase(cx, "mediaBar.rate", &[("rate", rate.into())])
}

/// The rows of a menu of speeds.
pub(crate) fn rate_items(rate: f64, rates: &[f64], change: &Told<f64>, cx: &App) -> Vec<MenuItem> {
    let item = |each: &f64| {
        let (each, change) = (*each, change.clone());
        MenuItem::radio(rate_words(each, cx), each == rate, move |_, window, cx| {
            change(each, window, cx)
        })
        .closes()
    };
    rates.iter().map(item).collect()
}

/// The speed as a button that says it and opens the choice of others.
pub(crate) fn rate_menu(
    id: impl Into<ElementId>,
    rate: f64,
    rates: &[f64],
    scale: Scale,
    change: Told<f64>,
    window: &mut Window,
    cx: &mut App,
) -> Menu {
    let t = tokens(window, cx);
    let items = rate_items(rate, rates, &change, cx);
    let over = scale == Scale::Picture;
    let (now, ink) = (rate_words(rate, cx), t.color("muted-foreground"));
    let name = format!("{}: {now}", word(cx, "mediaBar.speed"));
    let id = id.into();
    let size = if scale == Scale::Bar {
        ControlSize::Sm
    } else {
        ControlSize::Md
    };
    Menu::new((id.clone(), "menu"), items)
        .side(Side::Top)
        .align(Align::End)
        .min_width(px(96.0))
        .trigger(move |menu, _, cx| {
            Button::new(id, now)
                .named(name)
                .ghost()
                .size(size)
                .map(|b| if over { b.on_picture() } else { b.ink(ink) })
                .menu(menu.is_open(cx))
                .on_click(menu.toggles())
        })
}

pub(crate) struct Volume {
    /// As heard: 0 while muted.
    pub level: f32,
    pub muted: bool,
    /// Without the slider, where there is no room for it.
    pub compact: bool,
    pub on_picture: bool,
    pub mute: Option<Told<bool>>,
    pub change: Told<f32>,
}

/// Mute, and the volume beside it.
pub(crate) fn volume(id: impl Into<ElementId>, v: Volume, window: &mut Window, cx: &mut App) -> gpui::Div {
    let t = tokens(window, cx);
    let id = id.into();
    let Volume {
        level,
        muted,
        compact,
        on_picture,
        mute,
        change,
    } = v;
    let icon = match level {
        level if level <= 0.0 => icons::VOLUME_X,
        level if level < 0.5 => icons::VOLUME_1,
        _ => icons::VOLUME_2,
    };
    let name = word(cx, if muted { "mediaBar.unmute" } else { "mediaBar.mute" });
    let press = mute
        .clone()
        .map(|mute| -> Press { Rc::new(move |window, cx| mute(!muted, window, cx)) });
    let scale = if on_picture { Scale::Picture } else { Scale::Bar };
    let button = step_button((id.clone(), "mute"), icon, name, scale, press)
        .when(!on_picture, |b| b.ink(t.color("muted-foreground")));
    let scrubbed = change.clone();
    let tongue = locale(cx).to_owned();
    let slider = MediaSlider::new((id, "level"), word(cx, "mediaBar.volume"))
        .value(f64::from(level * 100.0).round())
        .max(100.0)
        .on_picture(on_picture)
        .written(move |level| format_percent(level.round() / 100.0, &tongue))
        .on_scrub(move |level, window, cx| {
            if let Some(level) = level {
                scrubbed(*level as f32 / 100.0, window, cx);
            }
        })
        .on_change(move |level, window, cx| {
            change(*level as f32 / 100.0, window, cx);
            if let Some(mute) = mute.as_ref().filter(|_| muted && *level > 0.0) {
                mute(false, window, cx);
            }
        });
    row()
        .flex_none()
        .gap(px(4.0))
        .child(button)
        .when(!compact, |v| v.child(div().flex().w(px(96.0)).child(slider)))
}

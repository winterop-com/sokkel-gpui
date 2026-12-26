//! The fullscreen view of the current item: a dark room in every theme, arranged as the layout of
//! the bar.

use std::rc::Rc;

use gpui::{
    App, Div, KeyDownEvent, Pixels, Role, SharedString, Size, Window, div, linear_color_stop, linear_gradient,
    prelude::*, px, relative,
};
use sokkel_gpui::{
    PaintExt, Segment, Segmented, TextExt, TextRole, Tokens, Weight, col, focus_inside, held_focus, icons, row, tokens,
    word,
};

use super::deck::{Deck, Draw};
use super::growth::PHONE;
use super::{MediaBarLayout, MediaChange, Ring};
use crate::controls::{Scale, step_button};

/// The width under which the rows view puts its transport under what plays.
const TABLET: f32 = 1280.0;

#[derive(IntoElement)]
pub(super) struct Screen {
    pub deck: Deck,
    pub layout: MediaBarLayout,
    pub room: Size<Pixels>,
    pub visualizer: Option<Draw>,
    pub ring: Option<Ring>,
    /// The names of the visualizer's looks, and the one drawn.
    pub looks: (Rc<[SharedString]>, usize),
    /// The words of what plays, and whether they show in the visualizer's place.
    pub lyrics: Option<Draw>,
    /// What the button that shows them is called.
    pub lyrics_name: SharedString,
    pub worded: bool,
    pub word: Rc<dyn Fn(bool, &mut Window, &mut App)>,
    /// Controls for what plays, at the end of the line under its title.
    pub actions: Option<Draw>,
}

impl RenderOnce for Screen {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let focus = held_focus((self.deck.id.clone(), "screen"), window, cx);
        let phone = f32::from(self.room.width) < PHONE;
        let view = match self.layout {
            MediaBarLayout::Rows => self.rows(phone, window, cx),
            MediaBarLayout::Panel => self.panel(phone, window, cx),
            MediaBarLayout::Stage => self.stage(phone, window, cx),
        };
        let quiet = t.color("muted-foreground");
        let ask = self.deck.ask.clone();
        let leave = Rc::new(move |window: &mut Window, cx: &mut App| ask(MediaChange::Fullscreen(false), window, cx));
        let speed = phone.then(|| self.deck.speed(Scale::Bar, window, cx)).flatten();
        let worded = self.lyrics.is_some().then(|| {
            let (word_it, on) = (self.word.clone(), self.worded);
            let id = (self.deck.id.clone(), "lyrics");
            let press = Rc::new(move |window: &mut Window, cx: &mut App| word_it(!on, window, cx));
            step_button(id, icons::MIC_VOCAL, self.lyrics_name.clone(), Scale::Bar, Some(press))
                .pressed(on)
                .ink(t.color(if on { "primary-ink" } else { "muted-foreground" }))
        });
        let looks = self.look_picker(phone, &t, cx);
        let exit = step_button(
            (self.deck.id.clone(), "leave"),
            icons::MINIMIZE_2,
            word(cx, "mediaBar.exitFullscreen"),
            Scale::Bar,
            Some(leave.clone()),
        )
        .ink(quiet);
        let room = div()
            .id("room")
            .role(Role::Dialog)
            .aria_label(word(cx, "mediaBar.nowPlaying"))
            .occlude()
            .w(self.room.width)
            .h(self.room.height)
            .bg(t.color("background"))
            .text_color(t.color("foreground"))
            .text_role(&t, TextRole::Body)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    leave(window, cx);
                }
            })
            .child(view.size_full())
            .child(
                row()
                    .absolute()
                    .top(px(12.0))
                    .right(px(12.0))
                    .gap(px(8.0))
                    .children(speed)
                    .children(worded)
                    .children(looks)
                    .child(exit),
            );
        focus_inside((self.deck.id.clone(), "room"), &focus, room)
    }
}

impl Screen {
    /// What stands in the middle: the lyrics while they show, else the visualizer.
    fn show(&self, window: &mut Window, cx: &mut App) -> Option<gpui::AnyElement> {
        let draw = match self.sung() {
            true => self.lyrics.as_ref(),
            false => self.visualizer.as_ref(),
        };
        draw.map(|draw| draw(window, cx))
    }

    /// The visualizer's looks side by side; on a phone, one button that goes to the next.
    fn look_picker(&self, phone: bool, t: &Tokens, cx: &App) -> Option<gpui::AnyElement> {
        let (names, drawn) = &self.looks;
        if names.len() < 2 || self.visualizer.is_none() || self.sung() {
            return None;
        }
        let (label, ask) = (word(cx, "mediaBar.visualizerKind"), self.deck.ask.clone());
        let id = (self.deck.id.clone(), "looks");
        if phone {
            let next = (drawn + 1) % names.len();
            let label = names
                .get(*drawn)
                .map_or(label.clone(), |name| format!("{label}: {name}").into());
            let press = Rc::new(move |window: &mut Window, cx: &mut App| ask(MediaChange::Look(next), window, cx));
            let button = step_button(id, icons::AUDIO_LINES, label, Scale::Bar, Some(press));
            return Some(button.ink(t.color("muted-foreground")).into_any_element());
        }
        let segments = names
            .iter()
            .enumerate()
            .map(|(nth, name)| Segment::new(nth.to_string(), name.clone()));
        let picker = Segmented::new(id, label, segments)
            .value(SharedString::from(drawn.to_string()))
            .on_change(move |value, window, cx| {
                if let Ok(nth) = value.parse() {
                    ask(MediaChange::Look(nth), window, cx)
                }
            });
        Some(picker.into_any_element())
    }

    fn sung(&self) -> bool {
        self.worded && self.lyrics.is_some()
    }

    fn cover(&self, side: f32, t: &Tokens) -> Div {
        self.deck.cover(px(side), t.radius("surface"), t).elevation(t, "pop")
    }

    fn transport(&self, window: &mut Window, cx: &mut App) -> Div {
        let t = tokens(window, cx);
        let transport = self.deck.transport(Scale::Screen, window, cx);
        row()
            .flex_none()
            .justify_center()
            .gap(px(12.0))
            .children(self.deck.shuffle(Scale::Panel, &t, cx))
            .child(transport)
            .children(self.deck.repeat(Scale::Panel, &t, cx))
    }

    fn ends(&self, window: &mut Window, cx: &mut App) -> Div {
        let speed = self.deck.speed(Scale::Panel, window, cx);
        let volume = self.deck.volume(false, window, cx);
        let extras = self.deck.extras(window, cx);
        row()
            .flex_none()
            .gap(px(8.0))
            .children(speed)
            .child(volume)
            .children(extras)
    }

    /// What plays at a screen's size, its title never cut: it wraps, a size smaller where it would
    /// run past two lines, or three on a phone.
    fn words(&self, phone: bool, center: bool, room: f32, window: &mut Window, cx: &mut App) -> Div {
        let t = tokens(window, cx);
        let sizes: &[(TextRole, Weight)] = match phone {
            true => &[
                (TextRole::Page, Weight::Semibold),
                (TextRole::DetailTitle, Weight::Medium),
            ],
            false => &[
                (TextRole::MediaTitle, Weight::Medium),
                (TextRole::Stat, Weight::Semibold),
                (TextRole::Page, Weight::Semibold),
            ],
        };
        let lines = if phone { 3.0 } else { 2.0 };
        // a line ends at a word, so it is not filled to its end
        let fits = |(role, _): &&(TextRole, Weight)| {
            t.role(*role).width(&self.deck.title, &t, window) <= px(room * lines * 0.9)
        };
        let (role, weight) = *sizes.iter().find(fits).unwrap_or(&sizes[sizes.len() - 1]);
        let eyebrow = self.deck.eyebrow(if phone { TextRole::Xs } else { TextRole::Sm }, &t);
        let by = self.deck.by().map(|by| {
            div()
                .min_w_0()
                .truncate()
                .text_role(&t, if phone { TextRole::Sm } else { TextRole::Page })
                .text_color(t.color("muted-foreground"))
                .child(by)
        });
        let actions = self.actions.as_ref().map(|actions| actions(window, cx));
        col()
            .min_w_0()
            .when(center, |words| words.w_full().text_center().items_center())
            .children(eyebrow)
            .child(
                div()
                    .w_full()
                    .text_role(&t, role)
                    .weight(&t, weight)
                    .child(self.deck.title()),
            )
            .child(
                row()
                    .min_w_0()
                    .gap(px(8.0))
                    .children(by)
                    .children(actions.map(|actions| row().flex_none().gap(px(4.0)).child(actions))),
            )
    }

    /// What plays across the head, the visualizer in the middle, the waveform along the foot.
    fn rows(&self, phone: bool, window: &mut Window, cx: &mut App) -> Div {
        let t = tokens(window, cx);
        let width = f32::from(self.room.width);
        let pad = px(if phone { 20.0 } else { 40.0 });
        let one_line = width >= TABLET;
        let cover = if phone { 72.0 } else { 144.0 };
        let room = width - 2.0 * f32::from(pad) - cover - 24.0 - if one_line { 560.0 } else { 0.0 };
        let what = row()
            .min_w_0()
            .items_end()
            .gap(px(if phone { 16.0 } else { 24.0 }))
            .child(self.cover(cover, &t))
            .child(self.words(phone, false, room, window, cx).flex_1());
        let transport = self.transport(window, cx);
        let head = if phone {
            what
        } else {
            let ends = self.ends(window, cx).h(px(56.0));
            match one_line {
                true => row()
                    .items_end()
                    .gap(px(32.0))
                    .child(what.flex_1())
                    .child(row().h(px(56.0)).child(self.transport(window, cx)))
                    .child(ends),
                false => col()
                    .gap(px(24.0))
                    .child(what)
                    .child(row().justify_between().child(self.transport(window, cx)).child(ends)),
            }
        };
        let show = self.show(window, cx);
        let (tall, large) = if phone { (64.0, false) } else { (112.0, true) };
        col()
            .px(pad)
            .pt(px(64.0))
            .pb(px(if phone { 24.0 } else { 40.0 }))
            .child(head.flex_none())
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .py(px(if phone { 20.0 } else { 32.0 }))
                    .children(show),
            )
            .child(self.deck.wave(tall, large, window, cx).flex_none())
            .when(phone, |view| view.child(transport.pt(px(16.0))))
    }

    /// What plays at the lower left over the visualizer, the waveform and the transport at the foot.
    fn panel(&self, phone: bool, window: &mut Window, cx: &mut App) -> Div {
        let t = tokens(window, cx);
        let ground = t.color("background");
        let pad = px(if phone { 20.0 } else { 40.0 });
        let cover = if phone { 88.0 } else { 208.0 };
        let room = f32::from(self.room.width) - 2.0 * f32::from(pad) - cover - 28.0;
        let sung = self.sung();
        let show = self.show(window, cx);
        let above = col().relative().flex_1().min_h_0().justify_end();
        let above = match sung {
            true => above.child(div().flex_1().min_h_0().pt(px(64.0)).mb(px(24.0)).children(show)),
            false => above
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .px(px(if phone { 12.0 } else { 32.0 }))
                        .pt(px(64.0))
                        .children(show),
                )
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(relative(0.5))
                        .bg(linear_gradient(
                            0.0,
                            linear_color_stop(ground, 0.0),
                            linear_color_stop(ground.opacity(0.0), 1.0),
                        )),
                ),
        };
        let above = above.child(
            row()
                .relative()
                .flex_none()
                .min_w_0()
                .items_end()
                .gap(px(if phone { 16.0 } else { 28.0 }))
                .px(pad)
                .child(self.cover(cover, &t))
                .child(self.words(phone, false, room, window, cx).flex_1()),
        );
        let (tall, gap) = if phone { (44.0, 20.0) } else { (64.0, 28.0) };
        let transport = self.transport(window, cx);
        let controls = match phone {
            true => transport,
            false => row().justify_between().child(transport).child(self.ends(window, cx)),
        };
        col().child(above).child(
            col()
                .flex_none()
                .gap(px(gap))
                .px(pad)
                .pt(px(gap))
                .pb(px(if phone { 24.0 } else { 32.0 }))
                .child(self.deck.wave(tall, !phone, window, cx))
                .child(controls),
        )
    }

    /// Everything on the middle line, the cover inside the visualizer.
    fn stage(&self, phone: bool, window: &mut Window, cx: &mut App) -> Div {
        let t = tokens(window, cx);
        let (width, height) = (f32::from(self.room.width), f32::from(self.room.height));
        let band = match phone {
            true => (width * 0.9).min(height * 0.4),
            false => (height * 0.46).min(440.0),
        };
        let sung = self.sung();
        let ring = self.ring.as_ref().filter(|_| !sung).and_then(|ring| ring(window, cx));
        let round = ring.is_some();
        let show = match ring {
            Some(ring) => {
                let deck = self.deck.clone();
                let ring = ring.middle(move |side, window, cx| deck.cover(side, side / 2.0, &tokens(window, cx)));
                Some(ring.into_any_element())
            }
            None => self.show(window, cx),
        };
        let middle = row()
            .relative()
            .flex_none()
            .w_full()
            .h(px(band))
            .justify_center()
            .children(show.map(|show| div().absolute().inset_0().child(show)))
            .when(!sung && !round, |middle| {
                middle.child(self.cover((band * 0.78).min(width * 0.8), &t).relative())
            });
        let pad = if phone { 20.0 } else { 40.0 };
        let room = (width - 2.0 * pad).min(768.0);
        let transport = self.transport(window, cx);
        let ends = (!phone).then(|| self.ends(window, cx));
        col()
            .justify_center()
            .items_center()
            .gap(px(if phone { 24.0 } else { 32.0 }))
            .px(px(pad))
            .pt(px(if phone { 56.0 } else { 64.0 }))
            .pb(px(if phone { 0.0 } else { 32.0 }))
            .child(middle)
            .child(
                col()
                    .flex_none()
                    .w(px(room))
                    .items_center()
                    .gap(px(if phone { 16.0 } else { 20.0 }))
                    .child(self.words(phone, true, room, window, cx))
                    .child(
                        self.deck
                            .wave(if phone { 44.0 } else { 56.0 }, !phone, window, cx)
                            .w_full(),
                    )
                    .child(transport)
                    .children(ends),
            )
    }
}

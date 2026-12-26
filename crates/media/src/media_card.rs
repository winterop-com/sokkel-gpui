//! One album, film or episode in a grid: the cover, then the title and a line below it.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, MouseButton, Pixels, Role, SharedString, Window, div, prelude::*, px,
    relative,
};
use sokkel_gpui::{
    Align, ControlSize, DragData, DragGrip, DragPreview, IconButton, Menu, MenuItem, Outline, PaintExt, TextExt,
    TextRole, TextSpec, Tokens, Tooltip, Weight, col, focus, focus_outline, icons, phrase, probe, ring, row,
    text_lines, tokens, word,
};

use crate::artwork::Artwork;
use crate::tiles::{More, Tiling, tiles};

type Press = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

enum Cover {
    Artwork(Artwork),
    Element(AnyElement),
}

/// A card. A press on the card opens it. On hover, a button on top of the cover plays the item.
#[derive(IntoElement)]
pub struct MediaCard {
    id: ElementId,
    title: SharedString,
    subtitle: Option<AnyElement>,
    cover: Cover,
    wide: bool,
    beside: bool,
    lines: Option<usize>,
    playing: bool,
    badge: Option<SharedString>,
    progress: Option<f32>,
    menu: Vec<MenuItem>,
    drag: Option<DragData>,
    open: Option<Press>,
    play: Option<Press>,
}

impl MediaCard {
    /// A card with a title. Without another cover, it has a drawn cover from the title.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        let title = title.into();
        Self {
            id: id.into(),
            cover: Cover::Artwork(Artwork::new(&title)),
            title,
            subtitle: None,
            wide: false,
            beside: false,
            lines: None,
            playing: false,
            badge: None,
            progress: None,
            menu: Vec::new(),
            drag: None,
            open: None,
            play: None,
        }
    }

    /// The maker and the year, or the number of the episode.
    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        self.subtitle = Some(subtitle.into().into_any_element());
        self
    }

    /// The app's own line below the title, such as a [`sokkel_gpui::MetaLine`].
    pub fn subtitle_element(mut self, subtitle: impl IntoElement) -> Self {
        self.subtitle = Some(subtitle.into_any_element());
        self
    }

    pub fn cover(mut self, cover: Artwork) -> Self {
        self.cover = Cover::Artwork(cover);
        self
    }

    /// The app's own element in place of the cover, which it fills, such as the [`crate::Waveform`]
    /// of a sound.
    pub fn cover_element(mut self, cover: impl IntoElement) -> Self {
        self.cover = Cover::Element(cover.into_any_element());
        self
    }

    /// Makes this a video, with a wide cover and a title of a maximum of two lines.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    /// Puts the cover beside the words, as in a list of the next items.
    pub fn beside(mut self) -> Self {
        self.beside = true;
        self
    }

    /// The maximum number of lines of the title.
    pub fn title_lines(mut self, lines: usize) -> Self {
        self.lines = Some(lines);
        self
    }

    /// Whether this is the current item.
    pub fn playing(mut self, playing: bool) -> Self {
        self.playing = playing;
        self
    }

    /// A short mark in the corner of the cover, such as the length of a video.
    pub fn badge(mut self, badge: impl Into<SharedString>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    /// The share of the item that the user has watched or heard, from 0 to 1.
    pub fn progress(mut self, share: f32) -> Self {
        self.progress = Some(share);
        self
    }

    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem>) -> Self {
        self.menu = items.into_iter().collect();
        self
    }

    /// The data of a drag of the card to another place on the page.
    pub fn drag(mut self, data: DragData) -> Self {
        self.drag = Some(data);
        self
    }

    pub fn on_open(mut self, open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.open = Some(Rc::new(open));
        self
    }

    /// Called to play the item without opening it.
    pub fn on_play(mut self, play: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.play = Some(Rc::new(play));
        self
    }
}

/// The cover's width when it stands beside the words.
const BESIDE: Pixels = px(160.0);

impl MediaCard {
    /// The room its menu and its grip take beside the title.
    fn beside_title(&self, t: &Tokens) -> Pixels {
        let side = ControlSize::Sm.height(t);
        let side = if t.phone {
            side.max(t.length("spacing-finger"))
        } else {
            side
        };
        let buttons = usize::from(!self.menu.is_empty()) + usize::from(self.drag.is_some());
        (side + px(4.0 - 6.0)) * buttons as f32
    }
}

impl RenderOnce for MediaCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let id = self.id.clone();
        let over = window.use_keyed_state((id.clone(), "over"), cx, |_, _| false);
        let own = focus((id.clone(), "open"), window, cx);
        let play_focus = focus((id.clone(), "play"), window, cx);
        let hovered = *over.read(cx);
        let radius = t.radius("surface");
        let outline = focus_outline(&t);
        let square = !self.wide;
        let watched = self
            .progress
            .map(|share| (share.clamp(0.0, 1.0) * 100.0).round())
            .filter(|percent| *percent > 0.0);
        let place = |mark: Div| match square {
            true => mark.right(px(8.0)).bottom(px(8.0)),
            false => mark.left(px(8.0)).top(px(8.0)),
        };
        let accent = |mark: Div, side: Pixels| {
            mark.flex()
                .items_center()
                .justify_center()
                .size(side)
                .rounded_full()
                .bg(t.color("primary"))
                .text_color(t.color("primary-foreground"))
                .elevation(&t, "pop")
        };
        let badge = self.badge.clone().map(|badge| {
            div()
                .absolute()
                .right(px(6.0))
                .bottom(px(if watched.is_some() { 10.0 } else { 6.0 }))
                .px(px(6.0))
                .py(px(2.0))
                .corner(&t, "mini")
                .bg(t.color_at("shade", 0.7))
                .text_color(t.color("on-shade"))
                .code_role(&t, TextRole::Xs)
                .child(badge)
        });
        let now = self.playing.then(|| {
            div()
                .id((id.clone(), "now"))
                .role(Role::Image)
                .aria_label(word(cx, "mediaCard.playing"))
                .absolute()
                .map(|mark| match square {
                    true => mark.right(px(8.0)).bottom(px(8.0)),
                    false => mark.left(px(8.0)).top(px(8.0)),
                })
                .child(accent(div(), px(32.0)).child(icons::VOLUME_2.size(px(16.0))))
        });
        let group = SharedString::from(format!("media/{id:?}"));
        let shown = hovered || own.visible || play_focus.visible;
        let play = self.play.clone().filter(|_| !self.playing).map(|play| {
            let name = format!("{}: {}", word(cx, "mediaCard.play"), self.title);
            let button = accent(div(), px(40.0))
                .id((id.clone(), "play"))
                .role(Role::Button)
                .aria_label(name.clone())
                .relative()
                .cursor_pointer()
                .track_focus(&play_focus.handle.clone().tab_stop(true))
                .on_click(move |event, window, cx| {
                    cx.stop_propagation();
                    play(event, window, cx);
                })
                .child(icons::PLAY.filled().size(px(16.0)))
                .when(play_focus.visible, |b| b.child(ring(outline, px(20.0), px(0.0))))
                .child(probe(name));
            let tooltip = Tooltip::new(word(cx, "mediaCard.play"));
            let button = tooltip.on((id.clone(), "play"), play_focus.visible, button, window, cx);
            let spot = div().absolute().when(!shown, |spot| spot.opacity(0.0));
            match square {
                true => place(spot).child(button),
                false => row()
                    .absolute()
                    .inset_0()
                    .justify_center()
                    .when(!shown, |s| s.opacity(0.0))
                    .child(button),
            }
        });
        let bar = watched.map(|percent| {
            div()
                .id((id.clone(), "watched"))
                .role(Role::Image)
                .aria_label(phrase(
                    cx,
                    "mediaCard.watched",
                    &[("percent", (percent as usize).into())],
                ))
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(4.0))
                .rounded_b(radius)
                .bg(t.color_at("shade", 0.4))
                .child(
                    div()
                        .h_full()
                        .w(relative(percent / 100.0))
                        .rounded_bl(radius)
                        .bg(t.color("primary")),
                )
        });
        let edge = Outline {
            color: t.color("border"),
            width: px(1.0),
            offset: px(0.0),
        };
        let cover = match self.cover {
            Cover::Artwork(artwork) if self.wide => artwork.wide().rounded(radius).into_any_element(),
            Cover::Artwork(artwork) => artwork.rounded(radius).into_any_element(),
            Cover::Element(element) => element,
        };
        let frame = div()
            .relative()
            .flex_none()
            .aspect_ratio(if square { 1.0 } else { 16.0 / 9.0 })
            .map(|frame| if self.beside { frame.w(BESIDE) } else { frame.w_full() })
            .rounded(radius)
            .bg(t.color("muted"))
            .when(hovered && self.open.is_some(), |frame| frame.elevation(&t, "pop"))
            // absolute, for a height that comes from the frame's shape is none to fill
            .child(div().absolute().inset_0().child(cover))
            .child(ring(edge, radius, px(0.0)))
            .children(bar)
            .children(badge)
            .children(now)
            .children(play);
        let lines = self.lines.unwrap_or(if self.beside || self.wide { 2 } else { 1 });
        let title = div()
            .text_role(&t, TextRole::Sm)
            .weight(&t, Weight::Medium)
            .when(self.playing, |title| title.text_color(t.color("primary-ink")))
            .map(|title| {
                if lines == 1 {
                    title.truncate()
                } else {
                    title.line_clamp(lines).text_ellipsis()
                }
            })
            .child(self.title.clone());
        let subtitle = self.subtitle.map(|words| {
            div()
                .text_role(&t, TextRole::Xs)
                .line_height(px(20.0))
                .text_color(t.color("muted-foreground"))
                .when(!self.beside, |line| line.truncate())
                .child(words)
        });
        let carried = window.use_keyed_state((id.clone(), "carried"), cx, |_, _| false);
        if !cx.has_active_drag() && *carried.read(cx) {
            carried.update(cx, |carried, _| *carried = false);
        }
        let grip = self.drag.clone().map(|data| {
            let label = phrase(cx, "mediaCard.drag", &[("title", (&self.title).into())]);
            let carried = carried.clone();
            let grip = DragGrip::new((id.clone(), "grip"), label, data)
                .size(ControlSize::Sm)
                .on_lift(move |_, _, cx| carried.update(cx, |carried, _| *carried = true));
            if own.visible {
                grip
            } else {
                grip.on_hover(group.clone())
            }
        });
        let menu = (!self.menu.is_empty()).then(|| {
            let (id, words) = (id.clone(), word(cx, "mediaCard.menu"));
            let name = format!("{words}: {}", self.title);
            Menu::new((id.clone(), "menu"), self.menu)
                .align(Align::End)
                .min_width(px(176.0))
                .trigger(move |menu, _, cx| {
                    IconButton::new((id, "more"), icons::ELLIPSIS, name)
                        .tooltip(words)
                        .menu(menu.is_open(cx))
                        .on_click(menu.toggles())
                })
        });
        let words = row()
            .items_start()
            .min_w_0()
            .gap(px(4.0))
            .when(self.beside, |words| words.flex_1())
            .child(col().flex_1().min_w_0().child(title).children(subtitle))
            .children(grip.map(|grip| own_press(grip).mr(px(-6.0))))
            .children(menu.map(|menu| own_press(menu).mr(px(-6.0))));
        // under the rest, so the card's own controls take their presses first
        let cover = self.open.map(|open| {
            div()
                .id((id.clone(), "open"))
                .role(Role::Button)
                .aria_label(self.title.clone())
                .absolute()
                .inset_0()
                .rounded(radius)
                .cursor_pointer()
                .track_focus(&own.handle.clone().tab_stop(true))
                .on_click(move |event, window, cx| open(event, window, cx))
                .when(own.visible, |cover| {
                    let away = Outline {
                        offset: px(4.0),
                        ..outline
                    };
                    cover.child(ring(away, radius, px(0.0)))
                })
                .child(probe(self.title.clone()))
        });
        let faded = *carried.read(cx);
        div()
            .id(id)
            .group(group)
            .role(Role::Article)
            .relative()
            .w_full()
            .min_w_0()
            .flex()
            .map(|card| match self.beside {
                true => card.items_start().gap(px(12.0)),
                false => card.flex_col().gap(px(10.0)),
            })
            .when(faded, |card| card.opacity(0.4))
            .on_hover(move |now, _, cx| {
                over.update(cx, |over, cx| {
                    *over = *now;
                    cx.notify();
                })
            })
            .children(cover)
            .child(frame)
            .child(words)
            .when_some(self.drag, |card, data| {
                card.on_drag(data, move |data, offset, window, cx| {
                    carried.update(cx, |carried, _| *carried = true);
                    DragPreview::new(data, offset, window, cx)
                })
            })
    }
}

/// A control that lies over what opens the card, which must not hear its presses too.
fn own_press(control: impl IntoElement) -> Div {
    div()
        .flex_none()
        .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(control)
}

/// Media cards in as many columns as fit, all with the same width.
#[derive(IntoElement)]
pub struct MediaGrid {
    id: ElementId,
    cards: Vec<MediaCard>,
    wide: bool,
    min: Option<Pixels>,
    label: Option<SharedString>,
}

impl MediaGrid {
    pub fn new(id: impl Into<ElementId>, cards: impl IntoIterator<Item = MediaCard>) -> Self {
        Self {
            id: id.into(),
            cards: cards.into_iter().collect(),
            wide: false,
            min: None,
            label: None,
        }
    }

    /// Makes the covers wide, as for videos.
    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    /// The minimum width of a card.
    pub fn min(mut self, min: impl Into<Pixels>) -> Self {
        self.min = Some(min.into());
        self
    }

    /// A description of the content of the grid, for a screen reader.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl RenderOnce for MediaGrid {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = tokens(window, cx);
        let wide = self.wide;
        let spec = TextSpec {
            weight: t.weight(Weight::Medium),
            ..t.role(TextRole::Sm)
        };
        let line = px(spec.line_height);
        let words = px(10.0 + 20.0) + line;
        // a wide card's title may take two lines, unless the card says one, and its row is then a line taller
        let titles: Vec<_> = self
            .cards
            .iter()
            .map(|card| (card.title.clone(), card.beside_title(&t), card.lines.unwrap_or(2)))
            .collect();
        let faces = t.clone();
        let more: More = Rc::new(move |nth, width, window| {
            let (title, taken, most) = &titles[nth];
            if *most == 1 || text_lines(title, spec, width - *taken, &faces, window) == 1 {
                px(0.0)
            } else {
                line
            }
        });
        let tiling = Tiling {
            min: self.min.unwrap_or(px(if wide { 240.0 } else { 152.0 })),
            gap: px(20.0),
            row_gap: Some(px(24.0)),
            height: Rc::new(move |width| if wide { width * 9.0 / 16.0 } else { width } + words),
            more: wide.then_some(more),
            large: None,
        };
        let mut cards: Vec<_> = self.cards.into_iter().map(Some).collect();
        let count = cards.len();
        div()
            .id(self.id)
            .w_full()
            .when_some(self.label, |grid, label| grid.role(Role::Region).aria_label(label))
            .child(tiles(tiling, count, move |nth, _, _| match cards[nth].take() {
                Some(card) => card.into_any_element(),
                None => gpui::Empty.into_any_element(),
            }))
    }
}

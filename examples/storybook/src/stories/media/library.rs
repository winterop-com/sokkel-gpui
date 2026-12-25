use std::rc::Rc;

use gpui::{App, Context, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    DragData, IconButton, MenuItem, MetaLine, Moved, PaintExt, TextExt, TextRole, col, icons, row, scroll_area,
    scroll_state, tokens,
};
use sokkel_gpui_media::{
    Artwork, ArtworkCover, ArtworkHue, ArtworkMotif, CAPTION_SIZES, CaptionBackground, CaptionChoice, CaptionColor,
    CaptionEdge, CaptionStyle, CaptionTrack, Captions, CaptionsMenu, MediaCard, MediaGrid, Queue, QueueOptions, Track,
    TrackList, TrackProgress, VideoPicture, Waveform,
};

use super::street;
use crate::{Stage, Story, still};

/// The fictional album the stories play.
pub fn album() -> Vec<Track> {
    let songs = [
        ("nightly-export", "Nightly Export", 252.0),
        ("sync-inventory", "Sync Inventory", 198.0),
        ("harbor-lights", "Harbor Lights", 341.0),
        ("juniper", "Juniper", 226.0),
        ("larkspur-road", "Larkspur Road, After the Rain", 415.0),
    ];
    let song = |(at, (id, title, length)): (usize, &(&'static str, &'static str, f64))| {
        Track::new(*id, *title, *length).number(at + 1)
    };
    songs.iter().enumerate().map(song).collect()
}

fn artwork(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let hue = |nth: usize| ArtworkHue::ALL[nth % ArtworkHue::ALL.len()];
    let motifs = ArtworkMotif::ALL.into_iter().enumerate().map(|(nth, motif)| {
        let cover = ArtworkCover {
            motif,
            from: hue(nth),
            to: hue(nth + 3),
        };
        div().size(px(104.0)).child(Artwork::of(cover).framed())
    });
    let wide = ["harbor", "juniper", "larkspur"].map(|seed| {
        div()
            .w(px(160.0))
            .h(px(90.0))
            .child(Artwork::new(seed).wide().rounded(t.radius("surface")))
    });
    let picture = Artwork::picture(street::frame(&t, 4.0)).framed();
    col()
        .w_full()
        .gap(px(16.0))
        .child(row().gap(px(12.0)).children(motifs.collect::<Vec<_>>()))
        .child(
            row()
                .gap(px(12.0))
                .children(wide)
                .child(div().size(px(90.0)).child(picture))
                .child(
                    div()
                        .size(px(36.0))
                        .child(Artwork::new("tidevann").rounded(t.radius("mini"))),
                ),
        )
}

fn choices() -> [MenuItem; 2] {
    [
        MenuItem::action("Play next", |_, _, _| {})
            .icon(icons::LIST_PLUS)
            .into(),
        MenuItem::action("Remove", |_, _, _| {})
            .icon(icons::TRASH_2)
            .destructive()
            .into(),
    ]
}

fn albums(_: &mut Window, _: &mut App) -> impl IntoElement + use<> {
    let card = |id: &'static str, title: &'static str, by: &'static str| {
        MediaCard::new(id, title)
            .subtitle(by)
            .on_open(|_, _, _| {})
            .on_play(|_, _, _| {})
    };
    MediaGrid::new(
        "albums",
        [
            card("tides", "Tides", "Ada \u{b7} 2026").menu(choices()),
            card("low-water", "Low Water", "Grace \u{b7} 2025").playing(true),
            card(
                "harbor",
                "Harbor, Recorded at Night by the Old Pier",
                "Linus \u{b7} 2024",
            ),
            card("juniper", "Juniper", "Margaret \u{b7} 2026")
                .cover(Artwork::new("juniper-2"))
                .drag(DragData::new("album", "juniper", "Juniper")),
        ],
    )
    .label("Albums")
}

fn videos(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let card = |id: &'static str, title: &'static str, by: &'static str| {
        MediaCard::new(id, title)
            .subtitle(by)
            .wide()
            .on_open(|_, _, _| {})
            .on_play(|_, _, _| {})
    };
    col()
        .w_full()
        .gap(px(24.0))
        .child(
            MediaGrid::new(
                "videos",
                [
                    card(
                        "gate",
                        "Harbor gate, the week the storm took the outer pier",
                        "Ada \u{b7} yesterday",
                    )
                    .cover(Artwork::picture(street::frame(&t, 4.0)))
                    .badge("12:05")
                    .progress(0.4)
                    .menu(choices()),
                    card("export", "What nightly-export does", "Grace \u{b7} 3 days ago").badge("4:12"),
                    card("yard", "Juniper yard", "Linus \u{b7} live").playing(true),
                ],
            )
            .wide()
            .min(px(200.0)),
        )
        .child(
            div().w(px(400.0)).child(
                card("next", "How sync-inventory keeps two harbors in step", "Margaret")
                    .beside()
                    .badge("22:40"),
            ),
        )
}

/// A sound as loud as `at` says, swelling and falling.
fn swell(at: usize) -> f32 {
    let x = at as f32 / 48.0;
    ((x * 9.0).sin().abs() * 0.7 + (x * 31.0).sin().abs() * 0.3) * (1.0 - (x - 0.5).abs())
}

fn sounds(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let levels: Rc<[f32]> = (0..48).map(swell).collect();
    let ink = t.color("primary");
    let card = |id: &'static str, title: &'static str, place: &'static str, badge: &'static str| {
        let wave = Waveform::new(levels.clone()).bars(2.0, 1.0).no_fade();
        let cover = div().size_full().px(px(8.0)).text_color(ink).child(wave);
        let facts = MetaLine::new().item(place).item("48 kHz");
        MediaCard::new(id, title)
            .wide()
            .title_lines(1)
            .cover_element(cover)
            .subtitle_element(facts)
            .badge(badge)
            .on_open(|_, _, _| {})
    };
    let alone = |wave: Waveform| div().h(px(64.0)).flex_1().min_w_0().child(wave);
    let cards = [
        card("wind", "Wind over the ridge", "Juniper ridge", "0:24"),
        card("water", "Water on the pier", "Harbor", "0:31"),
        card("rails", "Rails, far off", "Larkspur", "0:12"),
    ];
    col()
        .w_full()
        .gap(px(24.0))
        .child(MediaGrid::new("sounds", cards).wide().min(px(160.0)))
        .child(
            row()
                .gap(px(24.0))
                .child(alone(Waveform::new(levels.clone())))
                .child(alone(Waveform::new(levels.clone()).bars(3.0, 3.0).no_fade().flat())),
        )
}

fn lists(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let covers: Vec<_> = album()
        .into_iter()
        .map(|track| {
            let cover = Artwork::new(&track.id);
            track.artwork(cover).subtitle("Ada").meta("Tides")
        })
        .collect();
    let starred = |track: &Track, window: &mut Window, cx: &mut App| {
        let t = tokens(window, cx);
        let on = track.id == "juniper";
        let id = SharedString::from(format!("star-{}", track.id));
        let star = if on { icons::STAR.filled() } else { icons::STAR };
        IconButton::new(id, star, "Star")
            .pressed(on)
            .ink(t.color(if on { "primary-ink" } else { "muted-foreground" }))
    };
    let mut discs = album();
    for (nth, track) in discs.iter_mut().enumerate() {
        track.disc = Some(if nth < 2 { 1 } else { 2 });
    }
    col()
        .w_full()
        .gap(px(20.0))
        .child(
            TrackList::new("covers", covers)
                .current(Some("sync-inventory".into()))
                .playing(true)
                .progress(TrackProgress::Bar, 80.0)
                .actions(starred)
                .on_play(|_, _, _| {}),
        )
        .child(
            row()
                .w_full()
                .items_start()
                .gap(px(20.0))
                .child(
                    div().flex_1().min_w_0().child(
                        TrackList::new("discs", discs)
                            .current(Some("harbor-lights".into()))
                            .progress(TrackProgress::Left, 41.0)
                            .on_play(|_, _, _| {}),
                    ),
                )
                .child(
                    div().flex_1().min_w_0().text_color(t.color("foreground")).child(
                        TrackList::new("linked", album())
                            .plain()
                            .on_open(|_, _, _| {})
                            .on_play(|_, _, _| {}),
                    ),
                ),
        )
}

fn library(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let scroll = scroll_state("library", window, cx);
    let tracks: Vec<_> = (1..=4000)
        .map(|nth| {
            let id = format!("run-{nth}");
            Track::new(
                id.clone(),
                format!("Harbor recording {nth}"),
                60.0 + f64::from(nth % 240),
            )
            .number(nth)
        })
        .collect();
    let list = TrackList::new("long", tracks)
        .current(Some("run-1200".into()))
        .playing(true)
        .follow(&scroll)
        .plain()
        .on_play(|_, _, _| {});
    scroll_area("library", window, cx, |area| area.pr(px(12.0)).child(list)).size_full()
}

struct UpNext {
    queue: Queue<SharedString>,
    playlist: Vec<SharedString>,
}

impl Render for UpNext {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let tracks = album();
        let next: Vec<Track> = self
            .queue
            .ordered()
            .iter()
            .filter_map(|entry| tracks.iter().find(|track| track.id == entry.item))
            .map(|track| Track {
                number: None,
                ..track.clone().artwork(Artwork::new(&track.id)).subtitle("Ada")
            })
            .collect();
        let moves = cx.listener(|this, step: &Moved, _, cx| {
            this.queue = this.queue.moved(step.from, step.to);
            cx.notify();
        });
        let play = cx.listener(|this, id: &SharedString, _, cx| {
            if let Some(index) = this.queue.items().iter().position(|item| item == id) {
                this.queue = this.queue.play(index);
                cx.notify();
            }
        });
        let takes = cx.listener(|this, data: &DragData, _, cx| {
            this.playlist.push(data.label.clone());
            cx.notify();
        });
        let hovered = t.color("accent");
        let list = TrackList::new("next", next)
            .current(self.queue.item().cloned())
            .playing(true)
            .drag("track")
            .on_play(move |id, window, cx| play(id, window, cx))
            .on_move(moves);
        crate::page().child(
            row()
                .w_full()
                .items_start()
                .gap(px(20.0))
                .child(div().flex_1().min_w_0().child(list))
                .child(
                    col()
                        .w(px(180.0))
                        .min_h(px(120.0))
                        .flex_none()
                        .gap(px(4.0))
                        .p(px(12.0))
                        .corner(&t, "surface")
                        .border_1()
                        .border_color(t.color("border"))
                        .child(div().text_role(&t, TextRole::Label).child("Evening list"))
                        .children(
                            self.playlist
                                .iter()
                                .map(|title| div().truncate().text_role(&t, TextRole::Help).child(title.clone())),
                        )
                        .drag_over::<DragData>(move |style, _, _, _| style.bg(hovered))
                        .on_drop(takes)
                        .child(sokkel_gpui::probe("Evening list")),
                ),
        )
    }
}

fn up_next(cx: &mut App) -> gpui::AnyView {
    let items = album().into_iter().map(|track| track.id).collect();
    cx.new(|_| UpNext {
        queue: Queue::new(items, QueueOptions::default()),
        playlist: Vec::new(),
    })
    .into()
}

/// From the middle of one thing to the middle of another.
fn between(s: &mut Stage, from: &str, to: &str) -> [gpui::Point<gpui::Pixels>; 2] {
    [s.find(from).center(), s.find(to).center()]
}

fn captions(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let t = tokens(window, cx);
    let said = "The water leaves the harbor wall,\nand every boat lies down";
    let styles = [
        CaptionStyle::default(),
        CaptionStyle {
            color: CaptionColor::Yellow,
            background: CaptionBackground::Translucent,
            edge: CaptionEdge::None,
            size: CAPTION_SIZES[3],
        },
        CaptionStyle {
            color: CaptionColor::Cyan,
            background: CaptionBackground::Solid,
            edge: CaptionEdge::None,
            ..Default::default()
        },
        CaptionStyle {
            edge: CaptionEdge::Shadow,
            size: CAPTION_SIZES[4],
            ..Default::default()
        },
    ];
    let pictures = styles.into_iter().enumerate().map(|(nth, style)| {
        let picture = VideoPicture::new(("captioned", nth), street::frame(&t, 4.0));
        div()
            .w(px(360.0))
            .child(picture.layer(Captions::new(said).style(style)))
    });
    row()
        .w_full()
        .flex_wrap()
        .gap(px(16.0))
        .children(pictures.collect::<Vec<_>>())
}

struct Captioned {
    choice: CaptionChoice,
    style: CaptionStyle,
}

impl Render for Captioned {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(window, cx);
        let choose = cx.listener(|this, choice: &CaptionChoice, _, cx| {
            this.choice = choice.clone();
            cx.notify();
        });
        let restyle = cx.listener(|this, style: &CaptionStyle, _, cx| {
            this.style = *style;
            cx.notify();
        });
        let tracks = [
            CaptionTrack::new("English").language("en").first(),
            CaptionTrack::new("Norsk").language("nb"),
        ];
        let words = match &self.choice {
            CaptionChoice::Off => None,
            CaptionChoice::Track(key) if key == "nb" => Some("Vannet forlater havnemuren"),
            _ => Some("The water leaves the harbor wall"),
        };
        let menu = CaptionsMenu::new("captions", tracks)
            .choice(self.choice.clone())
            .style(self.style)
            .on_choose(choose)
            .on_style(restyle);
        let shown = words.map(|words| Captions::new(words).style(self.style).lift(px(36.0)));
        let picture = VideoPicture::new("video", street::frame(&t, 4.0));
        let picture = match shown {
            Some(shown) => picture.layer(shown),
            None => picture,
        };
        crate::page().child(
            div()
                .relative()
                .w_full()
                .child(picture)
                .child(div().absolute().right(px(8.0)).bottom(px(8.0)).child(menu)),
        )
    }
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Artwork", "covers", (740.0, 260.0), |_, cx| still(cx, artwork)),
        Story::new("Media card", "albums", (760.0, 270.0), |_, cx| still(cx, albums))
            .act("hover", |s| s.hover("Tides"))
            .act("focus", |s| s.keys("tab"))
            .act("drags", |s| s.hover("Juniper")),
        Story::new("Media card", "videos", (700.0, 350.0), |_, cx| still(cx, videos)).act("menu", |s| {
            s.click("More actions: Harbor gate, the week the storm took the outer pier")
        }),
        Story::new("Waveform", "of a sound", (640.0, 310.0), |_, cx| still(cx, sounds)),
        Story::new("Track list", "looks", (760.0, 620.0), |_, cx| still(cx, lists))
            .act("hover", |s| s.hover("Play Juniper")),
        Story::new("Track list", "dragged out", (520.0, 190.0), |_, cx| {
            still(cx, |_, _| {
                let few: Vec<_> = album().into_iter().take(3).collect();
                TrackList::new("few", few).on_play(|_, _, _| {}).drag("track")
            })
        })
        .light_only()
        .act("carried", |s| s.keys("tab tab space")),
        Story::new("Track list", "library", (480.0, 320.0), |_, cx| still(cx, library)).light_only(),
        Story::new("Queue", "in the listener's order", (620.0, 300.0), |_, cx| up_next(cx))
            .act("dragged", |s| {
                let [from, to] = between(s, "Move Nightly Export", "Move Harbor Lights");
                s.drag_and_hold(from, to);
            })
            .act("moved by key", |s| {
                s.click("Move Nightly Export");
                s.keys("down down");
            })
            .act("dropped elsewhere", |s| {
                let [from, to] = between(s, "Move Juniper", "Evening list");
                s.drag(from, to);
            }),
        Story::new("Captions", "looks", (800.0, 470.0), |_, cx| still(cx, captions)).light_only(),
        Story::new("Captions", "menu", (560.0, 340.0), |_, cx| {
            cx.new(|_| Captioned {
                choice: CaptionChoice::Unset,
                style: CaptionStyle::default(),
            })
            .into()
        })
        .light_only()
        .act("open", |s| s.click("Captions")),
    ]
}

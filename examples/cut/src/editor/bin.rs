//! The media bin: the pictures and the sounds to cut from, each dragged onto a track of its kind,
//! placed at the playhead when pressed, or after what is on its track from its menu.

use gpui::{Context, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{DragData, GroupLabel, MenuItem, col, icons, scroll_area, tokens};
use sokkel_gpui_media::{Artwork, MediaCard, MediaGrid, Waveform};

use crate::app::{Cut, Hand};
use crate::media::{SOURCES, Source};
use crate::model::{TrackKind, length_text};
use crate::pages::projects::blank;

use super::{MEDIA, Place};

/// How many bars a sound's card draws.
const BARS: usize = 48;

/// A sound's levels gathered into bars, the loudest of each run.
fn bars_of(levels: &[f32]) -> Vec<f32> {
    let each = (levels.len() / BARS).max(1);
    let runs = levels.chunks(each).take(BARS);
    runs.map(|run| run.iter().copied().fold(0.0, f32::max)).collect()
}

fn card(source: &'static Source, app: &mut Cut, hand: &Hand, window: &mut Window, cx: &mut Context<Cut>) -> MediaCard {
    let add = move |place| hand.press(move |app, window, cx| app.add_source(source, place, window, cx));
    let card = MediaCard::new(source.id, source.name)
        .wide()
        .subtitle(source.place)
        .title_lines(1)
        .badge(length_text(source.duration))
        .drag(DragData::new(MEDIA, source.id, source.name))
        .menu([
            MenuItem::action("Add at the playhead", add(Place::Playhead))
                .icon(icons::PLUS)
                .into(),
            MenuItem::action("Add at the end", add(Place::End))
                .icon(icons::ARROW_RIGHT_TO_LINE)
                .into(),
        ])
        .on_open(add(Place::Playhead));
    if source.kind == TrackKind::Video {
        return match app.stills.picture(source, source.poster(), window, cx) {
            Some(still) => card.cover(Artwork::picture(still).wide()),
            None => card.cover_element(blank(window, cx)),
        };
    }
    let levels = app.stills.levels(source, cx);
    let bars = levels.map(|levels| Waveform::new(bars_of(&levels)).bars(2.0, 1.0).no_fade());
    let ink = tokens(window, cx).color("primary");
    card.cover_element(div().size_full().px(px(8.0)).text_color(ink).children(bars))
}

pub fn draw(app: &mut Cut, hand: &Hand, window: &mut Window, cx: &mut Context<Cut>) -> impl IntoElement + use<> {
    let mut kinds = Vec::new();
    for (kind, label) in [(TrackKind::Video, "Pictures"), (TrackKind::Audio, "Sound")] {
        let sources = SOURCES.iter().filter(|source| source.kind == kind);
        let cards: Vec<MediaCard> = sources.map(|source| card(source, app, hand, window, cx)).collect();
        let grid = MediaGrid::new(SharedString::from(label), cards)
            .wide()
            .min(px(120.0))
            .label(label);
        kinds.push(col().gap(px(12.0)).child(GroupLabel::new(label)).child(grid));
    }
    let list = col().p(px(12.0)).gap(px(24.0)).children(kinds);
    scroll_area("bin", window, cx, |area| area.child(list)).flex_1()
}

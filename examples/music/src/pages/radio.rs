//! Radio: stations that never run out, each making new songs in its style, what the one playing
//! makes next, and the stations the listener started from an artist, an album or a song.

use std::rc::Rc;

use gpui::{AnyElement, prelude::*};
use sokkel_gpui::{MenuItem, PageHeader, Section, icons};
use sokkel_gpui_media::{Artwork, MediaCard, MediaGrid, Track, TrackList};

use crate::app::{Hand, Music};
use crate::catalog::{Station, stations};
use crate::songs::{Lead, track};

fn card(app: &Music, station: &Station, own: bool, hand: &Hand) -> MediaCard {
    let on_air = app
        .player
        .radio
        .as_ref()
        .is_some_and(|radio| radio.station == station.id);
    let play = || {
        let station = station.clone();
        hand.press(move |app, _, cx| app.play_station(&station, cx))
    };
    let card = MediaCard::new(station.id.clone(), station.name.clone())
        .subtitle(station.about.clone())
        .cover(Artwork::of(station.cover))
        .badge(station.style.name())
        .playing(app.player.playing && on_air)
        .on_open(play())
        .on_play(play());
    if !own {
        return card;
    }
    let id = station.id.clone();
    let remove = hand.press(move |app, _, _| app.library.stations.retain(|made| made.id != id));
    let item = MenuItem::action("Remove station", remove);
    card.menu([item.icon(icons::TRASH_2).destructive().into()])
}

pub fn draw(app: &Music, hand: &Hand) -> Vec<AnyElement> {
    let header = PageHeader::new("header", "Radio")
        .description("Stations that never run out: each one makes a new song in its style as the last one ends.");
    let mut page = vec![header.into_any_element()];
    if let Some(source) = app.player.source.as_ref().filter(|_| app.player.radio.is_some()) {
        let next = app.player.queue.up_next();
        let coming: Rc<[Track]> = next
            .iter()
            .filter_map(|next| app.library.song(&next.item.song))
            .map(|song| track(app, song.id.clone(), &song, Lead::Cover))
            .collect();
        let section = Section::new("coming", "Coming up").flat().meta(source.label.clone());
        page.push(section.child(TrackList::new("coming", coming)).into_any_element());
    }
    let cards = stations().iter().map(|station| card(app, station, false, hand));
    page.push(
        Section::new("stations", "Stations")
            .flat()
            .meta(stations().len().to_string())
            .child(MediaGrid::new("stations", cards).label("Stations"))
            .into_any_element(),
    );
    let made: Vec<Station> = app.library.stations.iter().filter_map(|made| made.station()).collect();
    let section = Section::new("made", "Your stations")
        .flat()
        .meta(made.len().to_string());
    let section = match made.is_empty() {
        true => {
            section.description("Start radio from an artist, an album or a song, from its menu, and it is kept here.")
        }
        false => {
            let cards = made.iter().map(|station| card(app, station, true, hand));
            section.child(MediaGrid::new("made", cards).label("Your stations"))
        }
    };
    page.push(section.into_any_element());
    page
}

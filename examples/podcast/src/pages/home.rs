//! Listen now: what was left halfway, what plays next, and the latest from the shows followed.

use gpui::{AnyElement, prelude::*};
use sokkel_gpui::{PageHeader, Section, icons};
use sokkel_gpui_media::{Artwork, MediaCard, MediaGrid, format_length};

use super::newest;
use crate::app::{Hand, Podcast};
use crate::backend::EpisodeState;
use crate::catalog::episode_by_id;
use crate::parts::{EpisodeList, goes, nothing, press, small};
use crate::script::length_of;

fn started_card(app: &Podcast, row: &EpisodeState, hand: &Hand) -> Option<MediaCard> {
    let podcasts = &app.podcasts;
    let episode = episode_by_id(&row.id)?;
    let (show, length) = (episode.of(), length_of(&row.id));
    let left = format_length(length - row.position);
    let card = MediaCard::new(row.id.clone(), episode.title)
        .subtitle(format!("{} \u{b7} {left} left", show.title))
        .cover(Artwork::of(show.cover))
        .playing(podcasts.playing && podcasts.current() == Some(&row.id))
        .progress((row.position / length) as f32)
        .on_open(goes(hand, format!("episode/{}", row.id)))
        .on_play(press(hand, |podcasts| podcasts.play(&episode.id, None)));
    Some(card)
}

pub fn draw(app: &Podcast, hand: &Hand) -> Vec<AnyElement> {
    let podcasts = &app.podcasts;
    let header =
        PageHeader::new("header", "Listen now").description("Pick up where you left off, or start something new.");
    let mut page = vec![header.into_any_element()];

    let mut started: Vec<_> = podcasts
        .episodes
        .iter()
        .filter(|row| row.position > 0.0 && !row.played)
        .collect();
    started.sort_by_key(|row| std::cmp::Reverse(row.heard));
    let cards: Vec<_> = started
        .into_iter()
        .take(6)
        .filter_map(|row| started_card(app, row, hand))
        .collect();
    if !cards.is_empty() {
        let grid = MediaGrid::new("started", cards).label("Continue listening");
        page.push(
            Section::new("continue", "Continue listening")
                .child(grid)
                .into_any_element(),
        );
    }

    let next = podcasts.player.queue.iter().filter_map(|id| episode_by_id(id));
    let next: Vec<_> = next.take(4).collect();
    if !next.is_empty() {
        let list = EpisodeList::plain(next).draw("up-next", app, hand);
        let section = Section::new("next", "Up next")
            .flush()
            .action(small("queue", "Queue").on_click(goes(hand, "queue")))
            .child(list);
        page.push(section.into_any_element());
    }

    let mut latest = newest(podcasts, |row| row.out && !row.played);
    latest.retain(|episode| podcasts.follows(episode.show));
    latest.truncate(8);
    let section = Section::new("latest", "Latest from your shows").flush();
    let section = match latest.is_empty() {
        true => section.child(nothing(
            icons::COMPASS,
            "Nothing new to play",
            "Follow a few shows and their latest episodes are listed here.",
            Some(small("discover", "Discover").on_click(goes(hand, "discover"))),
        )),
        false => section.child(EpisodeList::plain(latest).draw("latest-episodes", app, hand)),
    };
    page.push(section.into_any_element());
    page
}

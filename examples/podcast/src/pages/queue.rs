//! The queue: what plays now, and what plays after it, in an order the listener sets.

use gpui::{AnyElement, prelude::*};
use sokkel_gpui::{PageHeader, Section, icons};

use crate::app::{Asked, Hand, Podcast};
use crate::catalog::episode_by_id;
use crate::parts::{EpisodeList, Extra, goes, nothing, press, small, spoken};
use crate::script::length_of;

pub fn draw(app: &Podcast, hand: &Hand) -> Vec<AnyElement> {
    let podcasts = &app.podcasts;
    let queue: Vec<_> = podcasts
        .player
        .queue
        .iter()
        .filter_map(|id| episode_by_id(id))
        .collect();
    let left = queue.iter().map(|episode| {
        let heard = podcasts.episode(&episode.id).filter(|row| !row.played);
        length_of(&episode.id) - heard.map_or(0.0, |row| row.position)
    });
    let count = match queue.len() {
        0 => "Empty".to_owned(),
        count => format!("{count} up next, {}", spoken(left.sum())),
    };
    let next = small("play-next", "Play next")
        .icon(icons::SKIP_FORWARD)
        .disabled(queue.is_empty())
        .on_click(press(hand, |podcasts| {
            podcasts.play_next();
        }));
    let clear = small("clear", "Clear")
        .icon(icons::LIST_X)
        .disabled(queue.is_empty())
        .on_click(hand.press(|app, _, _| app.asked = Some(Asked::ClearQueue)));
    let header = PageHeader::new("header", "Queue")
        .count(count)
        .action(next)
        .action(clear);
    let mut page = vec![header.into_any_element()];
    if let Some(now) = podcasts.current().and_then(|id| episode_by_id(id)) {
        let title = if podcasts.playing { "Now playing" } else { "Paused" };
        let list = EpisodeList::plain(vec![now]).draw("now-playing", app, hand);
        page.push(Section::new("now", title).flush().child(list).into_any_element());
    }
    let section = Section::new("next", "Up next").flush();
    let section = match queue.is_empty() {
        true => section.child(nothing(
            icons::LIST_ORDERED,
            "Nothing up next",
            "Add episodes from their menu, with Play next or Add to queue, and they play here in the order you drag \
             them into.",
            Some(small("to-new", "New episodes").on_click(goes(hand, "inbox"))),
        )),
        false => section.child(
            EpisodeList {
                extra: Some(Extra::Unqueue),
                sorts: true,
                ..EpisodeList::plain(queue)
            }
            .draw("up-next", app, hand),
        ),
    };
    page.push(section.into_any_element());
    page
}

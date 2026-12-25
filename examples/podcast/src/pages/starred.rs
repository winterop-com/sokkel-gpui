//! The episodes the listener starred, the newest first.

use gpui::{AnyElement, prelude::*};
use sokkel_gpui::{PageHeader, icons};

use super::newest;
use crate::app::{Hand, Podcast};
use crate::parts::{EpisodeList, episodes_word, nothing};

pub fn draw(app: &Podcast, hand: &Hand) -> Vec<AnyElement> {
    let starred = newest(&app.podcasts, |row| row.starred);
    let header = PageHeader::new("header", "Starred").count(episodes_word(starred.len()));
    let list = match starred.is_empty() {
        true => nothing(
            icons::STAR,
            "Nothing starred",
            "Star an episode from its row or its page, and it is kept here.",
            None,
        )
        .into_any_element(),
        false => EpisodeList::new(starred).draw("starred", app, hand).into_any_element(),
    };
    vec![header.into_any_element(), list]
}

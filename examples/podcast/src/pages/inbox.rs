//! New: the episodes of the shows followed not yet heard or archived, the newest first.

use gpui::{AnyElement, prelude::*};
use sokkel_gpui::{Button, PageHeader, icons};

use super::newest;
use crate::app::{Hand, Podcast};
use crate::parts::{EpisodeList, Extra, episodes_word, nothing, press, small};
use crate::state::Podcasts;

pub fn draw(app: &Podcast, hand: &Hand) -> Vec<AnyElement> {
    let podcasts = &app.podcasts;
    let waiting = newest(podcasts, |row| row.inbox);
    let checking = podcasts.checking();
    let check = || -> Button {
        small("check", if checking { "Checking" } else { "Check for new" })
            .icon(icons::REFRESH_CW)
            .turning(checking)
            .disabled(checking)
            .on_click(press(hand, |podcasts| podcasts.check_for_new(true)))
    };
    let archive = small("archive-all", "Archive all")
        .icon(icons::ARCHIVE)
        .disabled(waiting.is_empty())
        .on_click(press(hand, Podcasts::archive_all));
    let header = PageHeader::new("header", "New")
        .count(episodes_word(waiting.len()))
        .action(check())
        .action(archive);
    let list = match waiting.is_empty() {
        true => nothing(
            icons::INBOX,
            "All caught up",
            "New episodes of the shows you follow land here until you play or archive them.",
            Some(check()),
        )
        .into_any_element(),
        false => EpisodeList {
            extra: Some(Extra::Archive),
            ..EpisodeList::new(waiting)
        }
        .draw("new", app, hand)
        .into_any_element(),
    };
    vec![header.into_any_element(), list]
}

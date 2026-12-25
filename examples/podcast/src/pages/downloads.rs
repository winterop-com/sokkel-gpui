//! Downloads: the episodes kept on this device and those on their way, with the room they take.

use gpui::{AnyElement, prelude::*};
use sokkel_gpui::{PageHeader, Section, icons};

use super::newest;
use crate::app::{Asked, Hand, Podcast};
use crate::backend::{Download, size_of};
use crate::parts::{EpisodeList, goes, megabytes, nothing, small};
use crate::state::Podcasts;

/// How many episodes are kept, and the room they take.
pub fn kept(podcasts: &Podcasts) -> (usize, String) {
    let kept = newest(podcasts, |row| row.download == Download::Kept);
    let size = kept.iter().map(|episode| size_of(&episode.id)).sum();
    (kept.len(), megabytes(size))
}

pub fn draw(app: &Podcast, hand: &Hand) -> Vec<AnyElement> {
    let podcasts = &app.podcasts;
    let running = newest(podcasts, |row| row.download == Download::Running);
    let rows = newest(podcasts, |row| row.download == Download::Kept);
    let (count, size) = kept(podcasts);
    let none = running.is_empty() && rows.is_empty();
    let remove = small("remove-all", "Remove all")
        .icon(icons::TRASH_2)
        .disabled(none)
        .on_click(hand.press(|app, _, _| app.asked = Some(Asked::RemoveDownloads)));
    let header = PageHeader::new("header", "Downloads")
        .count(format!("{count} kept, {size}"))
        .action(remove);
    let mut page = vec![header.into_any_element()];
    if !running.is_empty() {
        let section = Section::new("downloading", "Downloading")
            .flush()
            .meta(running.len().to_string());
        let list = EpisodeList::plain(running).draw("running", app, hand);
        page.push(section.child(list).into_any_element());
    }
    if !rows.is_empty() {
        let list = EpisodeList::plain(rows).draw("kept", app, hand);
        let section = Section::new("on-this-device", "On this device").flush().meta(size);
        page.push(section.child(list).into_any_element());
    }
    if none {
        let nothing = nothing(
            icons::DOWNLOAD,
            "No downloads",
            "Download an episode from its row to keep it on this device, or turn on automatic downloads in Settings.",
            Some(small("settings", "Settings").on_click(goes(hand, "settings"))),
        );
        page.push(nothing.into_any_element());
    }
    page
}

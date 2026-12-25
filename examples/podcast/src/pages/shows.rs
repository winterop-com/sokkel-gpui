//! The shows the listener follows, by title.

use gpui::{AnyElement, prelude::*};
use sokkel_gpui::{PageHeader, icons};
use tidevann_shared::order::locale_compare;

use crate::app::{Hand, Podcast};
use crate::catalog::SHOWS;
use crate::parts::{goes, nothing, show_grid, small};

pub fn draw(app: &Podcast, hand: &Hand) -> Vec<AnyElement> {
    let mut followed: Vec<_> = SHOWS.iter().filter(|show| app.podcasts.follows(show.id)).collect();
    followed.sort_by(|a, b| locale_compare(a.title, b.title, false));
    let discover = || {
        small("discover", "Discover")
            .icon(icons::COMPASS)
            .on_click(goes(hand, "discover"))
    };
    let header = PageHeader::new("header", "Shows")
        .count(format!("{} followed", followed.len()))
        .action(discover());
    let body = match followed.is_empty() {
        true => nothing(
            icons::PODCAST,
            "No shows yet",
            "Follow a show from Discover, and its new episodes come to New.",
            Some(discover()),
        )
        .into_any_element(),
        false => show_grid(app, followed, "Shows you follow", hand).into_any_element(),
    };
    vec![header.into_any_element(), body]
}

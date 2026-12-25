//! Every artist, by name or by how many albums they made, filtered by what is typed.

use gpui::{AnyElement, App, prelude::*};
use sokkel_gpui::{PageHeader, icons};
use sokkel_gpui_media::MediaGrid;
use tidevann_shared::order::locale_compare;

use super::{clears, filters, typed};
use crate::app::{Hand, Music};
use crate::catalog::{albums, albums_of_artist, artists};
use crate::songs::{artist_card, nothing};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArtistOrder {
    #[default]
    Name,
    Albums,
}

const ORDERS: [(ArtistOrder, &str); 2] = [(ArtistOrder::Name, "Name"), (ArtistOrder::Albums, "Most albums")];

pub fn draw(app: &Music, hand: &Hand, cx: &App) -> Vec<AnyElement> {
    let (filter, order) = (&app.filters.artists, app.artist_order);
    let words = typed(filter, cx);
    let mut shown: Vec<_> = artists()
        .iter()
        .filter(|artist| artist.name.to_lowercase().contains(&words))
        .collect();
    shown.sort_by(|a, b| {
        let name = || locale_compare(&a.name, &b.name, false);
        match order {
            ArtistOrder::Name => name(),
            ArtistOrder::Albums => {
                let made = |id| albums_of_artist(id).len();
                made(&b.id).cmp(&made(&a.id)).then_with(name)
            }
        }
    });
    let grid = match shown.is_empty() {
        true => {
            let says = format!(
                "No artist in the library is called \u{201c}{}\u{201d}.",
                filter.read(cx).value()
            );
            nothing(icons::MIC_VOCAL, "No artist matches", says, clears(filter)).into_any_element()
        }
        false => {
            let cards = shown.into_iter().map(|artist| artist_card(app, artist, hand));
            MediaGrid::new("artists", cards).label("Artists").into_any_element()
        }
    };
    vec![
        PageHeader::new("header", "Artists")
            .count(format!("{} artists, {} albums", artists().len(), albums().len()))
            .into_any_element(),
        filters(
            filter,
            &ORDERS,
            order,
            |app, order| app.artist_order = order,
            None,
            hand,
        )
        .into_any_element(),
        grid,
    ]
}

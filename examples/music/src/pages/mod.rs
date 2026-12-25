//! The pages, one of them drawn at a time.

mod album;
mod albums;
mod artist;
pub mod artists;
mod downloads;
mod favorites;
mod playlist;
mod playlists;
mod radio;
mod results;
pub mod tracks;

use gpui::{AnyElement, App, Context, Entity, SharedString, Window, prelude::*};
use sokkel_gpui::{Button, ControlSize, InputState, SearchField, Segment, Segmented, Toolbar, icons};

use crate::app::{Hand, Music};

/// The page an address names, and what of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    Albums,
    Album(String),
    Artists,
    Artist(String),
    Tracks,
    Favorites,
    Downloads,
    Radio,
    Playlists,
    Playlist(String),
    Search(String),
    Nowhere,
}

impl Page {
    pub fn of(path: &[String]) -> Self {
        let rest = path.get(1..).unwrap_or_default().join("/");
        let one = !rest.is_empty();
        match path.first().map_or("", String::as_str) {
            "albums" if one => Self::Album(rest),
            "" | "albums" => Self::Albums,
            "artists" if one => Self::Artist(rest),
            "artists" => Self::Artists,
            "tracks" => Self::Tracks,
            "favorites" => Self::Favorites,
            "downloads" => Self::Downloads,
            "radio" => Self::Radio,
            "playlists" if one => Self::Playlist(rest),
            "playlists" => Self::Playlists,
            "search" => Self::Search(rest),
            _ => Self::Nowhere,
        }
    }

    /// The place in the rail it belongs to, and that place's name.
    pub fn place(&self) -> Option<(&'static str, &'static str)> {
        Some(match self {
            Self::Albums | Self::Album(_) => ("albums", "Albums"),
            Self::Artists | Self::Artist(_) => ("artists", "Artists"),
            Self::Tracks => ("tracks", "Tracks"),
            Self::Favorites => ("favorites", "Favorites"),
            Self::Downloads => ("downloads", "Downloads"),
            Self::Radio => ("radio", "Radio"),
            Self::Playlists | Self::Playlist(_) => ("playlists", "Playlists"),
            Self::Search(_) => ("search", "Search"),
            Self::Nowhere => return None,
        })
    }
}

/// The parts of the page, one under another; none for an address that leads nowhere.
pub fn draw(
    app: &Music,
    page: &Page,
    hand: &Hand,
    window: &mut Window,
    cx: &mut Context<Music>,
) -> Option<Vec<AnyElement>> {
    Some(match page {
        Page::Albums => albums::draw(app, hand, cx),
        Page::Album(id) => album::draw(app, id, hand, window, cx),
        Page::Artists => artists::draw(app, hand, cx),
        Page::Artist(id) => artist::draw(app, id, hand),
        Page::Tracks => tracks::draw(app, hand, cx),
        Page::Favorites => favorites::draw(app, hand),
        Page::Downloads => downloads::draw(app, hand),
        Page::Radio => radio::draw(app, hand),
        Page::Playlists => playlists::draw(app, hand),
        Page::Playlist(id) => playlist::draw(app, id, hand),
        Page::Search(query) => results::draw(app, query, hand),
        Page::Nowhere => return None,
    })
}

/// A page's filter and the ways to order what it lists, with its tools at the end.
fn filters<O: Copy + PartialEq + 'static>(
    filter: &Entity<InputState>,
    orders: &'static [(O, &'static str)],
    order: O,
    put: fn(&mut Music, O),
    tool: Option<Button>,
    hand: &Hand,
) -> Toolbar {
    let segments = orders.iter().map(|(_, label)| Segment::new(*label, *label));
    let now = orders
        .iter()
        .find(|(one, _)| *one == order)
        .map_or("", |(_, label)| label);
    let order = Segmented::new("order", "Order", segments)
        .value(SharedString::from(now))
        .on_change(hand.hear(move |app, to: &SharedString, _, _| {
            if let Some((order, _)) = orders.iter().find(|(_, label)| to == label) {
                put(app, *order);
            }
        }));
    let tools = sokkel_gpui::row().gap(gpui::px(8.0)).child(order).children(tool);
    Toolbar::new("filters", [])
        .search(SearchField::new(filter).placeholder("Filter"))
        .end(tools)
}

/// Empties a page's filter.
fn clears(filter: &Entity<InputState>) -> Option<(&'static str, Box<dyn Fn(&mut Window, &mut App)>)> {
    let filter = filter.clone();
    let clear =
        move |window: &mut Window, cx: &mut App| filter.update(cx, |filter, cx| filter.set_value("", window, cx));
    Some(("Clear the filter", Box::new(clear)))
}

/// A way out of an empty page.
fn leads(label: &'static str, path: &str, hand: &Hand) -> Option<(&'static str, Box<dyn Fn(&mut Window, &mut App)>)> {
    Some((label, Box::new(hand.go(path))))
}

fn play_button(label: &'static str) -> Button {
    let icon = if label == "Pause" { icons::PAUSE } else { icons::PLAY };
    Button::new("play", label).size(ControlSize::Sm).icon(icon.filled())
}

fn shuffle_button(label: &'static str) -> Button {
    Button::new("shuffle", label)
        .size(ControlSize::Sm)
        .outline()
        .icon(icons::SHUFFLE)
}

/// What is typed in a filter, as names are compared with it.
fn typed(filter: &Entity<InputState>, cx: &App) -> String {
    filter.read(cx).value().trim().to_lowercase()
}

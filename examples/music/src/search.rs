//! One search over the library, for the top bar's field, the palette and the page of results:
//! artists, albums and songs whose names hold every word typed, a name that starts with them first.

use gpui::SharedString;
use sokkel_gpui::{SearchGroup, SearchResult, icons};
use sokkel_gpui_media::Artwork;
use unicode_normalization::UnicodeNormalization as _;
use unicode_normalization::char::is_combining_mark;

use crate::catalog::{Album, Artist, Song, album_by_id, albums, artist_name, artists, songs};

/// How many of each kind the field and the palette list.
const LISTED: usize = 5;

/// A text as it is compared: without accents, in lower case.
fn fold(text: &str) -> String {
    let bare: String = text.nfd().filter(|c| !is_combining_mark(*c)).collect();
    bare.to_lowercase()
}

struct Query {
    whole: String,
    words: Vec<String>,
}

impl Query {
    /// How well a name answers: 0 not at all, higher better.
    fn score(&self, text: &str) -> u8 {
        let folded = fold(text);
        if !self.words.iter().all(|word| folded.contains(word)) {
            return 0;
        }
        if folded.starts_with(&self.whole) {
            return 4;
        }
        let begins = folded.split_whitespace().any(|part| part.starts_with(&self.words[0]));
        if begins { 3 } else { 2 }
    }

    /// The items that answer by their name, or by it `also` with more words, best first.
    fn ranked<T>(&self, items: &'static [T], name: fn(&T) -> &str, also: fn(&T) -> String) -> Vec<&'static T> {
        let score = |item: &T| match self.score(name(item)) {
            0 => u8::from(self.score(&format!("{} {}", name(item), also(item))) > 0),
            own => own,
        };
        let mut scored: Vec<_> = items.iter().map(|item| (score(item), item)).collect();
        scored.retain(|(score, _)| *score > 0);
        scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        scored.into_iter().map(|(_, item)| item).collect()
    }
}

/// What in the library answers a query, best first.
#[derive(Default)]
pub struct Found {
    pub artists: Vec<&'static Artist>,
    pub albums: Vec<&'static Album>,
    pub songs: Vec<&'static Song>,
}

fn title_of(album: &str) -> &'static str {
    album_by_id(album).map_or("", |album| album.title.as_str())
}

pub fn find(query: &str) -> Found {
    let whole = fold(query.trim());
    let words: Vec<String> = whole.split_whitespace().map(str::to_owned).collect();
    if words.is_empty() {
        return Found::default();
    }
    let query = Query { whole, words };
    Found {
        artists: query.ranked(artists(), |artist| &artist.name, |_| String::new()),
        albums: query.ranked(
            albums(),
            |album| &album.title,
            |album| artist_name(&album.artist).into(),
        ),
        songs: query.ranked(
            songs(),
            |song| &song.title,
            |song| format!("{} {}", artist_name(&song.artist), title_of(&song.album)),
        ),
    }
}

/// What answers a query by kind, a few of each and how many there are in all.
pub fn groups(query: &str) -> Vec<SearchGroup> {
    let found = find(query);
    let artists = found.artists.iter().take(LISTED).map(|artist| {
        let cover = artist.cover;
        SearchResult::new(artist.id.clone(), artist.name.clone())
            .detail(SharedString::from("Artist"))
            .artwork(move |_, _| Artwork::of(cover))
            .round()
    });
    let albums = found.albums.iter().take(LISTED).map(|album| {
        let cover = album.cover;
        SearchResult::new(album.id.clone(), album.title.clone())
            .detail(SharedString::from(format!(
                "{}, {}",
                artist_name(&album.artist),
                album.year
            )))
            .artwork(move |_, _| Artwork::of(cover))
    });
    let songs = found.songs.iter().take(LISTED).map(|song| {
        let detail = format!("{}, {}", artist_name(&song.artist), title_of(&song.album));
        SearchResult::new(song.id.clone(), song.title.clone())
            .detail(SharedString::from(detail))
            .icon(icons::MUSIC_2)
    });
    let groups = [
        SearchGroup::new("artists", "Artists", artists).total(found.artists.len()),
        SearchGroup::new("albums", "Albums", albums).total(found.albums.len()),
        SearchGroup::new("songs", "Songs", songs).total(found.songs.len()),
    ];
    groups.into_iter().filter(|group| !group.results.is_empty()).collect()
}

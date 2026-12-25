//! The search: what the palette finds as one types, and what its page finds and in which order.

use std::cmp::Reverse;

use crate::catalog::{CHANNELS, Channel, VIDEOS, Video};

/// What a video is found by.
pub fn text_of(video: &Video) -> String {
    let (channel, topic) = (video.channel().name, video.topic.id());
    format!("{} {channel} {} {topic}", video.title, video.description)
}

fn words_of(query: &str) -> Vec<String> {
    query.to_lowercase().split_whitespace().map(str::to_owned).collect()
}

/// Whether every word of `query` is in `text`; none is in it without a word.
fn holds(text: &str, query: &str) -> bool {
    let (text, words) = (text.to_lowercase(), words_of(query));
    !words.is_empty() && words.iter().all(|word| text.contains(word))
}

/// What the palette lists for a query.
pub fn glance(query: &str) -> (Vec<&'static Video>, Vec<&'static Channel>) {
    let videos = VIDEOS.iter().filter(|video| holds(&text_of(video), query));
    let channels = CHANNELS.iter().filter(|channel| {
        let text = format!("{} {} {}", channel.name, channel.handle, channel.about);
        holds(&text, query)
    });
    (videos.collect(), channels.collect())
}

/// How well a text answers the words: each counts, more in the title, and none may be missing.
fn score(title: &str, rest: &str, words: &[String]) -> u32 {
    let (title, rest) = (title.to_lowercase(), rest.to_lowercase());
    let each = words.iter().map(|word| match () {
        () if title.contains(word) => Some(3),
        () if rest.contains(word) => Some(1),
        () => None,
    });
    each.sum::<Option<u32>>().unwrap_or(0)
}

/// How the page orders the videos it finds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    #[default]
    Relevance,
    Date,
    Views,
}

impl Order {
    pub const ALL: [Self; 3] = [Self::Relevance, Self::Date, Self::Views];

    pub fn key(self) -> &'static str {
        match self {
            Self::Relevance => "relevance",
            Self::Date => "date",
            Self::Views => "views",
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Relevance => "Relevance",
            Self::Date => "Upload date",
            Self::Views => "Views",
        }
    }
}

/// The videos that answer a query, in order.
pub fn videos(query: &str, order: Order) -> Vec<&'static Video> {
    let words = words_of(query);
    let scored = VIDEOS
        .iter()
        .map(|video| (score(video.title, &text_of(video), &words), video));
    let mut found: Vec<_> = scored.filter(|(score, _)| *score > 0).collect();
    match order {
        Order::Relevance => found.sort_by_key(|(score, _)| Reverse(*score)),
        Order::Date => found.sort_by_key(|(_, video)| video.days),
        Order::Views => found.sort_by_key(|(_, video)| Reverse(video.views)),
    }
    found.into_iter().map(|(_, video)| video).collect()
}

pub fn channels(query: &str) -> Vec<&'static Channel> {
    let words = words_of(query);
    let answers = |channel: &&Channel| {
        let rest = format!("{} {} {}", channel.handle, channel.about, channel.region);
        score(channel.name, &rest, &words) > 0
    };
    CHANNELS.iter().filter(answers).collect()
}

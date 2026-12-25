//! What is kept for the listener: which shows they follow, where they are in each episode, the
//! queue and the player, their settings and the time they listened. The shows and the episodes
//! themselves are the catalog's.

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use sokkel_gpui::Zone;
use sokkel_gpui::dates::{ISO_DATE, format_date};

use crate::catalog::{SHOWS, episodes};
use crate::js::round;
use crate::script::{Seeded, length_of};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Download {
    #[default]
    Idle,
    Running,
    Kept,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShowState {
    pub id: SharedString,
    pub subscribed: bool,
    /// When it was followed, in milliseconds.
    pub since: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeState {
    pub id: SharedString,
    /// Whether it has come out, and when, in milliseconds.
    pub out: bool,
    pub out_at: i64,
    /// Where the listener left it, in seconds.
    pub position: f64,
    pub played: bool,
    pub starred: bool,
    /// Whether it waits in New.
    pub inbox: bool,
    pub download: Download,
    /// How far a download has come, from 0 to 1.
    pub progress: f64,
    /// When it was last heard, in milliseconds.
    pub heard: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Player {
    pub current: Option<SharedString>,
    /// The episodes to play after it, in order.
    pub queue: Vec<SharedString>,
    pub rate: f64,
    pub volume: f64,
    pub muted: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prefs {
    /// The speed a new episode starts at.
    pub speed: f64,
    /// How far the skip buttons move, in seconds.
    pub skip: u32,
    /// Whether the next in the queue plays when an episode ends.
    pub continue_queue: bool,
    /// Whether new episodes of followed shows download as they come out.
    pub auto_download: bool,
    /// Whether new episodes of followed shows go to New.
    pub inbox: bool,
    /// Whether an episode leaves New once played.
    pub archive_played: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            speed: 1.0,
            skip: 15,
            continue_queue: true,
            auto_download: true,
            inbox: true,
            archive_played: true,
        }
    }
}

/// Time listened on one day to one show.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Listen {
    pub day: String,
    pub show: SharedString,
    /// Seconds of the listener's time.
    pub seconds: i64,
    /// Seconds of the episodes heard, more than `seconds` when played faster.
    pub content: i64,
    /// Episodes played to the end.
    pub finished: i64,
}

pub const DAY: i64 = 86_400_000;

/// The day `offset` days from a moment, as `YYYY-MM-DD`.
pub fn day(offset: i64, from: i64, zone: &Zone) -> String {
    format_date(zone.day_at(from + offset * DAY), ISO_DATE)
}

const FOLLOWED: [&str; 5] = [
    "low-tide-hours",
    "harbor-log",
    "field-notes-larkspur",
    "juniper-weather",
    "tidevann-weekly",
];

pub fn seed_shows(now: i64) -> Vec<ShowState> {
    let seed = |(index, show): (usize, &crate::catalog::Show)| {
        let subscribed = FOLLOWED.contains(&show.id);
        ShowState {
            id: show.id.into(),
            subscribed,
            since: subscribed.then_some(now - (60 - index as i64) * DAY),
        }
    };
    SHOWS.iter().enumerate().map(seed).collect()
}

/// Where the listener is in a few episodes, as seconds in, and how many days ago they were heard.
const STARTED: [(&str, f64, i64); 3] = [
    ("low-tide-hours-3", 48.0, 0),
    ("tidevann-weekly-2", 31.0, 3),
    ("islands-one-by-one-2", 22.0, 3),
];
const STARRED: [&str; 4] = [
    "low-tide-hours-1",
    "lighthouse-stories-1",
    "tidevann-weekly-1",
    "rivers-and-deltas-3",
];
const KEPT: [&str; 4] = [
    "low-tide-hours-3",
    "low-tide-hours-4",
    "harbor-log-3",
    "juniper-weather-3",
];

pub fn seed_episodes(now: i64) -> Vec<EpisodeState> {
    let seed = |episode: &crate::catalog::Episode| {
        let id = &*episode.id;
        let (out, age) = (episode.age.is_some(), episode.age.unwrap_or(0));
        let followed = FOLLOWED.contains(&episode.show);
        let started = STARTED.iter().find(|(started, ..)| *started == id);
        let played = out && started.is_none() && followed && age > 12;
        let kept = KEPT.contains(&id);
        EpisodeState {
            id: episode.id.clone(),
            out,
            out_at: now - age * DAY,
            position: started.map_or(0.0, |(_, at, _)| *at),
            played,
            starred: STARRED.contains(&id),
            inbox: out && followed && !played && age <= 12,
            download: if kept { Download::Kept } else { Download::Idle },
            progress: if kept { 1.0 } else { 0.0 },
            heard: match started {
                Some((.., days)) => Some(now - days * DAY),
                None => played.then_some(now - (age - 1) * DAY),
            },
        }
    };
    episodes().iter().map(seed).collect()
}

pub fn seed_player() -> Player {
    Player {
        current: Some("low-tide-hours-3".into()),
        queue: ["tidevann-weekly-3", "juniper-weather-3", "field-notes-larkspur-3"]
            .map(SharedString::from)
            .to_vec(),
        rate: 1.0,
        volume: 0.8,
        muted: false,
    }
}

/// Two weeks of listening, made up the same way every time.
pub fn seed_listens(now: i64, zone: &Zone) -> Vec<Listen> {
    let mut random = Seeded::new("listens");
    let shows = [&FOLLOWED[..], &["islands-one-by-one", "lighthouse-stories"]].concat();
    let mut rows: Vec<Listen> = Vec::new();
    for offset in -13..=-1 {
        let count = 1 + (random.next_f64() * 3.0) as usize;
        for _ in 0..count {
            let show = shows[(random.next_f64() * shows.len() as f64) as usize];
            let day = day(offset, now, zone);
            let seconds = round(60.0 + random.next_f64() * 420.0);
            let fast = if random.next_f64() < 0.4 { 1.25 } else { 1.0 };
            let content = round(seconds * fast) as i64;
            let seconds = seconds as i64;
            if let Some(found) = rows.iter_mut().find(|row| row.day == day && row.show == show) {
                found.seconds += seconds;
                found.content += content;
                continue;
            }
            rows.push(Listen {
                day,
                show: show.into(),
                seconds,
                content,
                finished: (random.next_f64() * 3.0) as i64,
            });
        }
    }
    rows
}

/// What an episode takes on the device, in megabytes, as if encoded at 64 kbit/s.
pub fn size_of(id: &str) -> f64 {
    length_of(id) * 64.0 / 8.0 / 1024.0
}

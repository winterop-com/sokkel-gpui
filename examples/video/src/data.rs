//! What the viewer keeps on the site: the channels they follow, what they liked, what they watched
//! and where they stopped, their playlists, comments, downloads and settings.

use serde::{Deserialize, Serialize};
use sokkel_gpui::{CaptionChoice, CaptionStyle, Reaction, toggle_reaction};
use tidevann_shared::backend::{Collection, Row};

use crate::catalog::{Channel, Person, VIDEOS, VIEWER, Video, channel_by_id, video_by_id};
use crate::clips::Rendition;

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

macro_rules! rows {
    ($($kind:ty),*) => {
        $(impl Row for $kind {
            fn id(&self) -> &str {
                &self.id
            }
        })*
    };
}

rows!(Follow, Rating, Watched, Playlist, Comment, Download);

/// A channel the viewer follows, under the channel's id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Follow {
    pub id: String,
    pub since: i64,
}

/// What the viewer thinks of a video, under the video's id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rating {
    pub id: String,
    /// Liked, or disliked.
    pub like: bool,
}

/// A video the viewer watched, under its id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Watched {
    pub id: String,
    /// Where they stopped, in seconds.
    pub position: f64,
    pub at: i64,
    /// Seen to the end.
    pub finished: bool,
    pub times: u32,
}

/// A list of videos the viewer keeps: Watch later, or one of their own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub description: String,
    pub videos: Vec<String>,
    pub created: i64,
    pub updated: i64,
}

/// The id Watch later has among the playlists.
pub const WATCH_LATER: &str = "later";

impl Playlist {
    pub fn is_later(&self) -> bool {
        self.id == WATCH_LATER
    }

    pub fn holds(&self, video: &Video) -> bool {
        self.videos.iter().any(|id| id == video.id)
    }

    /// Its videos that are still on the site.
    pub fn shown(&self) -> Vec<&'static Video> {
        videos_of(self.videos.iter().map(String::as_str))
    }

    pub fn first(&self) -> Option<&'static Video> {
        video_by_id(self.videos.first()?)
    }
}

/// The videos of these ids, those that are still on the site.
pub fn videos_of<'a>(ids: impl IntoIterator<Item = &'a str>) -> Vec<&'static Video> {
    ids.into_iter().filter_map(video_by_id).collect()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Comment {
    pub id: String,
    pub video: String,
    /// The comment it answers; none for one on the video itself.
    pub parent: Option<String>,
    pub author: Person,
    pub text: String,
    pub at: i64,
    pub likes: u32,
    pub liked: bool,
    pub disliked: bool,
    pub pinned: bool,
    /// Reported by the viewer, and so hidden from them.
    pub reported: bool,
    pub reactions: Vec<Reaction>,
}

/// A video kept on this device, under its id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Download {
    pub id: String,
    pub rendition: Rendition,
    pub bytes: u64,
    pub at: i64,
}

/// The viewer's settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Plays what is next when a video ends, after a countdown.
    pub autoplay: bool,
    pub theater: bool,
    /// The speed every video starts at.
    pub rate: f64,
    /// The size every video plays at; Auto without one.
    pub quality: Option<Rendition>,
    pub captions: Captions,
    /// Keeps what is watched in the history.
    pub history: bool,
    /// Shows the stats over the picture.
    pub stats: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            autoplay: true,
            theater: false,
            rate: 1.0,
            quality: None,
            captions: Captions::default(),
            history: true,
            stats: false,
        }
    }
}

/// Whether captions show and how they look, by the names the library reads a style from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Captions {
    pub on: bool,
    size: f32,
    color: String,
    background: String,
    edge: String,
}

impl Default for Captions {
    fn default() -> Self {
        Self::of(true, CaptionStyle::default())
    }
}

/// The language of the one track a video has.
pub const ENGLISH: &str = "en";

impl Captions {
    fn of(on: bool, style: CaptionStyle) -> Self {
        Self {
            on,
            size: style.size,
            color: style.color.key().to_owned(),
            background: style.background.key().to_owned(),
            edge: style.edge.key().to_owned(),
        }
    }

    pub fn style(&self) -> CaptionStyle {
        let words = [&self.color, &self.background, &self.edge].map(|word| Some(word.as_str()));
        CaptionStyle::read(Some(self.size), words[0], words[1], words[2])
    }

    pub fn restyle(&mut self, style: CaptionStyle) {
        *self = Self::of(self.on, style);
    }

    pub fn choice(&self) -> CaptionChoice {
        match self.on {
            true => CaptionChoice::Track(ENGLISH.into()),
            false => CaptionChoice::Off,
        }
    }
}

/// Everything the viewer keeps.
pub struct Keeps {
    pub follows: Collection<Follow>,
    pub ratings: Collection<Rating>,
    pub history: Collection<Watched>,
    pub playlists: Collection<Playlist>,
    pub comments: Collection<Comment>,
    pub downloads: Collection<Download>,
}

/// The rows changed since the demo started, for the next start.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    follows: Option<Vec<Follow>>,
    ratings: Option<Vec<Rating>>,
    history: Option<Vec<Watched>>,
    playlists: Option<Vec<Playlist>>,
    comments: Option<Vec<Comment>>,
    downloads: Option<Vec<Download>>,
}

impl Keeps {
    /// As the demo starts at `now`.
    pub fn new(now: i64) -> Self {
        Self {
            follows: Collection::new("follows", follows(now)),
            ratings: Collection::new("ratings", ratings()),
            history: Collection::new("history", history(now)),
            playlists: Collection::new("playlists", playlists(now)),
            comments: Collection::new("comments", comments(now)),
            downloads: Collection::new("downloads", Vec::new()),
        }
    }

    pub fn kept(&self) -> Kept {
        Kept {
            follows: self.follows.kept(),
            ratings: self.ratings.kept(),
            history: self.history.kept(),
            playlists: self.playlists.kept(),
            comments: self.comments.kept(),
            downloads: self.downloads.kept(),
        }
    }

    pub fn restore(&mut self, kept: Kept) {
        self.follows.restore(kept.follows);
        self.ratings.restore(kept.ratings);
        self.history.restore(kept.history);
        self.playlists.restore(kept.playlists);
        self.comments.restore(kept.comments);
        self.downloads.restore(kept.downloads);
    }

    pub fn follows(&self, channel: &Channel) -> bool {
        self.follows.get(channel.id).is_some()
    }

    /// The channels followed, in the order they are kept.
    pub fn followed(&self) -> Vec<&'static Channel> {
        let rows = self.follows.rows().iter();
        rows.filter_map(|row| channel_by_id(&row.id)).collect()
    }

    pub fn follow(&mut self, channel: &Channel, on: bool, now: i64) {
        if !on {
            self.follows.remove(channel.id).ok();
        } else if !self.follows(channel) {
            let id = channel.id.to_owned();
            self.follows.insert([Follow { id, since: now }]).ok();
        }
    }

    /// How many follow a channel, the viewer among them.
    pub fn followers(&self, channel: &Channel) -> u32 {
        channel.followers + u32::from(self.follows(channel))
    }

    /// Whether the viewer likes a video or dislikes it.
    pub fn rating(&self, video: &Video) -> Option<bool> {
        self.ratings.get(video.id).map(|row| row.like)
    }

    pub fn rate(&mut self, video: &Video, like: Option<bool>) {
        let id = video.id.to_owned();
        match like {
            Some(like) => self.ratings.upsert(Rating { id, like }).map(|_| ()).ok(),
            None => self.ratings.remove(video.id).ok(),
        };
    }

    /// The videos liked, the latest first.
    pub fn liked(&self) -> Vec<&'static Video> {
        let liked = self.ratings.rows().iter().filter(|row| row.like);
        videos_of(liked.map(|row| row.id.as_str()))
    }

    pub fn seen(&self, video: &Video) -> Option<&Watched> {
        self.history.get(video.id)
    }

    /// Changes a video's row in the history, made the first time.
    pub fn watch(&mut self, video: &Video, now: i64, change: impl FnOnce(&mut Watched)) {
        let mut row = self.seen(video).cloned().unwrap_or(Watched {
            id: video.id.to_owned(),
            position: 0.0,
            at: now,
            finished: false,
            times: 0,
        });
        row.at = now;
        change(&mut row);
        self.history.upsert(row).ok();
    }

    /// The videos watched, the latest first.
    pub fn recent(&self) -> Vec<(&Watched, &'static Video)> {
        let rows = self.history.rows().iter();
        let mut recent: Vec<_> = rows.filter_map(|row| Some((row, video_by_id(&row.id)?))).collect();
        recent.sort_by_key(|(row, _)| std::cmp::Reverse(row.at));
        recent
    }

    /// How many have watched a video, the viewer's own times among them.
    pub fn views(&self, video: &Video) -> u32 {
        video.views + self.seen(video).map_or(0, |row| row.times)
    }

    /// The share of a video the viewer watched, all of it once finished.
    pub fn progress(&self, video: &Video) -> Option<f64> {
        let row = self.seen(video)?;
        Some(if row.finished {
            1.0
        } else {
            row.position / video.duration
        })
    }

    pub fn later(&self) -> Option<&Playlist> {
        self.playlists.get(WATCH_LATER)
    }

    /// The playlists the viewer made.
    pub fn own_lists(&self) -> impl Iterator<Item = &Playlist> {
        self.playlists.rows().iter().filter(|list| !list.is_later())
    }

    /// Watch later and then the viewer's own, by `key`.
    pub fn lists_by<K: Ord>(&self, key: impl Fn(&Playlist) -> K) -> Vec<&Playlist> {
        let mut lists: Vec<_> = self.playlists.rows().iter().collect();
        lists.sort_by_key(|list| (!list.is_later(), key(list)));
        lists
    }

    pub fn change_list(&mut self, id: &str, now: i64, change: impl FnOnce(&mut Playlist)) {
        let change = |list: &mut Playlist| {
            change(list);
            list.updated = now;
        };
        self.playlists.update(id, change).ok();
    }

    /// Puts a video at a playlist's end, or takes it out.
    pub fn put_in(&mut self, id: &str, video: &Video, on: bool, now: i64) {
        self.change_list(id, now, |list| {
            list.videos.retain(|one| one != video.id);
            if on {
                list.videos.push(video.id.to_owned());
            }
        });
    }

    pub fn new_list(&mut self, name: &str, video: Option<&Video>, now: i64) -> Option<Playlist> {
        let make = |id| Playlist {
            id,
            name: name.trim().to_owned(),
            description: String::new(),
            videos: video.map(|video| video.id.to_owned()).into_iter().collect(),
            created: now,
            updated: now,
        };
        self.playlists.create(make).ok()
    }

    /// The playlists' names, for a new one to have its own.
    pub fn list_names(&self) -> Vec<String> {
        self.playlists.rows().iter().map(|list| list.name.clone()).collect()
    }

    /// The comments under a video, but those the viewer reported.
    pub fn comments_on(&self, video: &Video) -> Vec<&Comment> {
        let rows = self.comments.rows().iter();
        rows.filter(|row| row.video == video.id && !row.reported).collect()
    }

    /// Says something under a video, or answers a comment.
    pub fn say(&mut self, video: &Video, parent: Option<&str>, text: &str, now: i64) {
        let make = |id| Comment {
            id,
            video: video.id.to_owned(),
            parent: parent.map(str::to_owned),
            author: VIEWER,
            text: text.trim().to_owned(),
            at: now,
            likes: 0,
            liked: false,
            disliked: false,
            pinned: false,
            reported: false,
            reactions: Vec::new(),
        };
        self.comments.create(make).ok();
    }

    /// Likes a comment or takes it back; a like ends a dislike.
    pub fn like_comment(&mut self, id: &str) {
        let like = |row: &mut Comment| {
            row.liked = !row.liked;
            if row.liked {
                row.likes += 1;
                row.disliked = false;
            } else {
                row.likes = row.likes.saturating_sub(1);
            }
        };
        self.comments.update(id, like).ok();
    }

    /// Dislikes a comment or takes it back; a dislike ends a like.
    pub fn dislike_comment(&mut self, id: &str) {
        let dislike = |row: &mut Comment| {
            row.disliked = !row.disliked;
            if row.disliked && std::mem::take(&mut row.liked) {
                row.likes = row.likes.saturating_sub(1);
            }
        };
        self.comments.update(id, dislike).ok();
    }

    pub fn react(&mut self, id: &str, emoji: &str, name: &str) {
        let react = |row: &mut Comment| row.reactions = toggle_reaction(&row.reactions, emoji, name);
        self.comments.update(id, react).ok();
    }

    /// Takes a comment away with every answer under it.
    pub fn unsay(&mut self, id: &str) {
        let rows = self.comments.rows().iter();
        let answers = rows.filter(|row| row.parent.as_deref() == Some(id));
        for answer in answers.map(|row| row.id.clone()).collect::<Vec<_>>() {
            self.unsay(&answer);
        }
        self.comments.remove(id).ok();
    }

    /// The bytes every download takes.
    pub fn downloaded(&self) -> u64 {
        self.downloads.rows().iter().map(|row| row.bytes).sum()
    }
}

fn follows(now: i64) -> Vec<Follow> {
    let follow = |(id, days): (&str, i64)| Follow {
        id: id.to_owned(),
        since: now - days * DAY,
    };
    [("harbor", 200), ("night", 40), ("tides", 10)].map(follow).to_vec()
}

fn ratings() -> Vec<Rating> {
    let liked = |id: &str| Rating {
        id: id.to_owned(),
        like: true,
    };
    ["aurora-fjord", "first-light", "island-ferry"].map(liked).to_vec()
}

fn history(now: i64) -> Vec<Watched> {
    let watched = |(id, position, ago, finished, times): (&str, f64, i64, bool, u32)| Watched {
        id: id.to_owned(),
        position,
        at: now - ago,
        finished,
        times,
    };
    [
        ("first-light", 17.0, 2 * HOUR, false, 1),
        ("tide-table", 0.0, 5 * HOUR, true, 2),
        ("island-ferry", 0.0, DAY + 3 * HOUR, true, 1),
        ("snow-pass", 24.0, 3 * DAY, false, 1),
        ("valley-line", 9.0, 6 * DAY, false, 1),
    ]
    .map(watched)
    .to_vec()
}

fn playlists(now: i64) -> Vec<Playlist> {
    let list = |id: &str, name: &str, description: &str, videos: [&str; 3], (created, updated): (i64, i64)| Playlist {
        id: id.to_owned(),
        name: name.to_owned(),
        description: description.to_owned(),
        videos: videos.map(str::to_owned).to_vec(),
        created: now - created * DAY,
        updated: now - updated * DAY,
    };
    vec![
        list(
            WATCH_LATER,
            "Watch later",
            "",
            ["night-train", "spring-tide", "aurora-night"],
            (90, 1),
        ),
        list(
            "coast-mornings",
            "Coast mornings",
            "Slow starts by the sea, for the first coffee.",
            ["first-light", "harbor-wakes", "boat-afloat"],
            (30, 4),
        ),
        list(
            "window-seat",
            "Window seat",
            "Long train rides, filmed from the window.",
            ["valley-line", "salt-flats", "night-train"],
            (12, 2),
        ),
    ]
}

/// What people say under any video, a few picked for each.
const SAID: [&str; 8] = [
    "Watched this twice already. The sound alone is worth it.",
    "Where exactly is this filmed? It looks a lot like the coast where I grew up.",
    "Perfect to have on while working. More of these, please.",
    "The pacing is exactly right: nothing rushed, nothing added.",
    "I would love a longer version of this one.",
    "Saved it for the next rainy evening.",
    "How long did this take to film? It must have been a lot of early mornings.",
    "This is the calmest thing I have seen all week.",
];

const REPLIES: [&str; 4] = [
    "Same here.",
    "Agreed, the ending especially.",
    "It is about an hour north of the city, past the old ferry quay.",
    "Thanks, that means a lot.",
];

/// A pinned comment by most channels' owners and a few by the rest, the first of them answered.
fn comments(now: i64) -> Vec<Comment> {
    let mut all = Vec::new();
    for (index, video) in VIDEOS.iter().enumerate() {
        let owner = video.channel().owner;
        let nth = index as i64;
        let at = |days: i64, hours: i64| now - days.min(video.days) * DAY - hours * HOUR - (nth % 5) * MINUTE * 7;
        let comment = |id: String, author, text: &str, at, likes: i64| Comment {
            id: format!("{}-{id}", video.id),
            video: video.id.to_owned(),
            parent: None,
            author,
            text: text.to_owned(),
            at,
            likes: likes.max(0) as u32,
            liked: false,
            disliked: false,
            pinned: false,
            reported: false,
            reactions: Vec::new(),
        };
        if index % 3 != 2 {
            let first = video.captions[0];
            let text = format!("Thank you for watching. {first} The next one is already in the works.");
            let reaction = |id: &'static str, label: &'static str, count| Reaction {
                id: id.into(),
                label: label.into(),
                count,
                mine: false,
            };
            all.push(Comment {
                pinned: true,
                reactions: vec![
                    reaction("\u{2764}\u{fe0f}", "red heart", 8 + nth % 5),
                    reaction("\u{1f389}", "party popper", 3),
                ],
                ..comment("owner".to_owned(), owner, &text, at(video.days, -1), 120 + nth * 37)
            });
        }
        let others = Person::ALL.into_iter().filter(|one| *one != owner && *one != VIEWER);
        let others: Vec<Person> = others.collect();
        for n in 0..2 + index % 3 {
            let author = others[(index + n) % others.len()];
            let (days, hours) = ((video.days - n as i64 - 1).max(0), n as i64 * 3);
            let likes = 90 - n as i64 * 31 - (nth % 7) * 9;
            let text = SAID[(index * 3 + n) % SAID.len()];
            let said = comment(format!("c{n}"), author, text, at(days, hours), likes);
            let parent = said.id.clone();
            all.push(said);
            if n == 0 {
                let answers = if owner == author { Person::Linus } else { owner };
                let text = REPLIES[index % REPLIES.len()];
                all.push(Comment {
                    parent: Some(parent),
                    ..comment(format!("c{n}-r"), answers, text, at(days, hours - 2), 4 + nth % 9)
                });
            }
        }
    }
    all
}

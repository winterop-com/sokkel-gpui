//! The workspace: its people, its conversations and what was said in them.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{Image, ImageSource, SharedString};
use serde::{Deserialize, Serialize};
use sokkel_gpui::files::BroughtFile;
use sokkel_gpui::mentions::{MentionPerson, mentions_in};
use tidevann_shared::backend::{Collection, Row};

use crate::seed;
use crate::words::size_of;

/// The person using the app.
pub const ME: &str = "ada";

/// Someone in the Tidevann workspace.
#[derive(Debug, PartialEq)]
pub struct Person {
    /// Their handle, what follows the `@`.
    pub id: &'static str,
    pub name: &'static str,
    pub role: &'static str,
    pub team: &'static str,
    pub city: &'static str,
    /// Their time zone, for the local time their profile shows.
    pub zone: &'static str,
    pub about: &'static str,
}

pub const PEOPLE: [Person; 4] = [
    Person {
        id: ME,
        name: "Ada Berg",
        role: "Platform engineer",
        team: "harbor",
        city: "Oslo",
        zone: "Europe/Oslo",
        about: "Keeps harbor’s deploys and the scheduler running.",
    },
    Person {
        id: "grace",
        name: "Grace Holm",
        role: "Platform lead",
        team: "harbor",
        city: "Bergen",
        zone: "Europe/Oslo",
        about: "On call this week. Ask about the api and the worker.",
    },
    Person {
        id: "linus",
        name: "Linus Dahl",
        role: "Data engineer",
        team: "juniper",
        city: "Stockholm",
        zone: "Europe/Stockholm",
        about: "Writes the import-orders and sync-inventory jobs.",
    },
    Person {
        id: "margaret",
        name: "Margaret Lund",
        role: "Product manager",
        team: "larkspur",
        city: "Reykjavík",
        zone: "Atlantic/Reykjavik",
        about: "Owns larkspur’s dashboards and the weekly send-digest.",
    },
];

pub fn person_of(id: &str) -> Option<&'static Person> {
    PEOPLE.iter().find(|person| person.id == id)
}

pub fn teammates() -> impl Iterator<Item = &'static Person> {
    PEOPLE.iter().filter(|person| person.id != ME)
}

/// A person's full name, "(you)" after the reader's own.
pub fn full_name(id: &str) -> String {
    let name = person_of(id).map_or(id, |person| person.name);
    if id == ME {
        format!("{name} (you)")
    } else {
        name.to_owned()
    }
}

/// The people as a text mentions them.
pub fn mentionable() -> Vec<MentionPerson> {
    PEOPLE
        .iter()
        .map(|person| MentionPerson::new(person.id, person.name).detail(person.role))
        .collect()
}

/// The ids of the people a text names.
pub fn named_in(text: &str) -> Vec<SharedString> {
    mentions_in(text, &mentionable())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Channel,
    Private,
    Direct,
}

/// A place to talk: a channel, a private channel, or a conversation with one person.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Channel {
    pub id: String,
    /// A channel's name without the `#`, or the other person's handle.
    pub name: String,
    pub kind: Kind,
    pub topic: String,
    pub members: Vec<String>,
    /// The place among the starred, while it is one.
    pub star: Option<i64>,
    /// The place among the channels, in the reader's own order.
    pub place: i64,
    /// When the reader last read it.
    pub read: i64,
    pub muted: bool,
    pub created: i64,
}

impl Channel {
    pub fn direct(&self) -> bool {
        self.kind == Kind::Direct
    }

    /// As its header and the rail write it: `#harbor`, or the person's handle.
    pub fn title(&self) -> String {
        match self.kind {
            Kind::Direct => self.name.clone(),
            _ => format!("#{}", self.name),
        }
    }

    /// Who is in it besides the reader.
    pub fn others(&self) -> impl Iterator<Item = &str> {
        self.members.iter().map(String::as_str).filter(|id| *id != ME)
    }
}

impl Row for Channel {
    fn id(&self) -> &str {
        &self.id
    }
}

/// A reaction to a message: the emoji, its name, and who gave it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Given {
    pub emoji: String,
    pub name: String,
    pub by: Vec<String>,
}

/// A file shared in a message.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SharedFile {
    pub id: String,
    pub name: String,
    pub detail: String,
    /// Where a picture lies on the disk.
    pub path: Option<PathBuf>,
    /// A picture pasted, which lasts until the app closes.
    #[serde(skip)]
    pub pasted: Option<Arc<Image>>,
}

impl SharedFile {
    pub fn brought(id: String, file: &BroughtFile) -> Self {
        let kind = file.name.rsplit_once('.').map(|(_, end)| end.to_uppercase());
        let size = size_of(file.size);
        Self {
            id,
            name: file.name.to_string(),
            detail: kind.map_or(size.clone(), |kind| format!("{kind}, {size}")),
            path: file.path.clone().filter(|_| file.picture().is_some()),
            pasted: file.pasted.clone(),
        }
    }

    /// The picture, for an image.
    pub fn picture(&self) -> Option<ImageSource> {
        let pasted = self.pasted.clone().map(ImageSource::from);
        pasted.or_else(|| self.path.clone().map(ImageSource::from))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub channel: String,
    pub author: String,
    pub at: i64,
    pub text: String,
    pub files: Vec<SharedFile>,
    pub reactions: Vec<Given>,
    /// The message a reply is under.
    pub parent: Option<String>,
    /// A reply also sent to the channel.
    pub also: bool,
    pub edited: Option<i64>,
    pub pinned: bool,
    pub saved: bool,
}

impl Message {
    pub fn mine(&self) -> bool {
        self.author == ME
    }

    /// Whether it shows in its conversation's own column: one not in a thread, or a reply also sent
    /// there.
    pub fn in_channel(&self) -> bool {
        self.parent.is_none() || self.also
    }

    /// Whether it names the reader.
    pub fn names_me(&self) -> bool {
        named_in(&self.text).iter().any(|id| id == ME)
    }
}

impl Row for Message {
    fn id(&self) -> &str {
        &self.id
    }
}

/// What the reader has not read in a conversation: the messages, and those that name them; every
/// one, where one person writes to them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unread {
    pub messages: usize,
    pub mentions: usize,
}

/// A thread the reader is in: they started it or replied in it.
pub struct Thread<'a> {
    pub parent: &'a Message,
    pub replies: Vec<&'a Message>,
}

impl Thread<'_> {
    pub fn latest(&self) -> i64 {
        self.replies.last().unwrap_or(&self.parent).at
    }

    /// How many replies came from others after `since`.
    pub fn fresh(&self, since: i64) -> usize {
        let fresh = |reply: &&&Message| !reply.mine() && reply.at > since;
        self.replies.iter().filter(fresh).count()
    }
}

/// What is kept of the workspace for the next start.
pub type Kept = (Option<Vec<Channel>>, Option<Vec<Message>>);

/// The conversations and every message in them.
pub struct Talks {
    pub channels: Collection<Channel>,
    pub messages: Collection<Message>,
}

impl Talks {
    pub fn seeded(now: i64) -> Self {
        let mut messages = seed::messages(now);
        // the newest first, as new ones come
        messages.sort_by_key(|message| message.at);
        messages.reverse();
        Self {
            channels: Collection::new("channel", seed::channels(now)),
            messages: Collection::new("message", messages),
        }
    }

    pub fn kept(&self) -> Kept {
        (self.channels.kept(), self.messages.kept())
    }

    pub fn restore(&mut self, (channels, messages): Kept) {
        self.channels.restore(channels);
        self.messages.restore(messages);
    }

    /// Every message, the oldest first.
    pub fn said(&self) -> impl DoubleEndedIterator<Item = &Message> {
        self.messages.rows().iter().rev()
    }

    /// The messages in a conversation's own column.
    pub fn column(&self, channel: &str) -> Vec<&Message> {
        self.said()
            .filter(|message| message.channel == channel && message.in_channel())
            .collect()
    }

    pub fn replies(&self, parent: &str) -> Vec<&Message> {
        self.said()
            .filter(|message| message.parent.as_deref() == Some(parent))
            .collect()
    }

    /// A conversation's title by its id.
    pub fn title(&self, channel: &str) -> String {
        self.channels.get(channel).map_or(channel.to_owned(), Channel::title)
    }

    pub fn unread(&self, channel: &Channel) -> Unread {
        let news = self.messages.rows().iter().filter(|message| {
            message.channel == channel.id && message.in_channel() && !message.mine() && message.at > channel.read
        });
        let (messages, named) = news.fold((0, 0), |(all, named), message| {
            (all + 1, named + usize::from(message.names_me()))
        });
        let mentions = if channel.direct() { messages } else { named };
        Unread { messages, mentions }
    }

    /// Every thread the reader started or replied in, the latest reply first.
    pub fn my_threads(&self) -> Vec<Thread<'_>> {
        let parents = self.said().filter(|message| message.parent.is_none());
        let mut threads: Vec<Thread> = parents
            .map(|parent| Thread {
                parent,
                replies: self.replies(&parent.id),
            })
            .filter(|thread| {
                let mine = thread.parent.mine() || thread.replies.iter().any(|reply| reply.mine());
                mine && !thread.replies.is_empty()
            })
            .collect();
        threads.sort_by_key(|thread| std::cmp::Reverse(thread.latest()));
        threads
    }

    /// Puts a message in under an id of its own, and gives the id.
    pub fn post(&mut self, message: Message) -> String {
        let made = self.messages.create(|id| Message { id, ..message });
        made.map(|message| message.id).unwrap_or_default()
    }

    pub fn change(&mut self, id: &str, change: impl FnOnce(&mut Message)) {
        self.messages.update(id, change).ok();
    }

    pub fn change_channel(&mut self, id: &str, change: impl FnOnce(&mut Channel)) {
        self.channels.update(id, change).ok();
    }

    /// Deletes a message with its replies.
    pub fn remove(&mut self, id: &str) {
        let mut gone: Vec<String> = self.replies(id).iter().map(|reply| reply.id.clone()).collect();
        gone.push(id.to_owned());
        for id in gone {
            self.messages.remove(&id).ok();
        }
    }

    /// Gives `who`'s reaction, or takes it back where they gave it already.
    pub fn toggle_reaction(&mut self, id: &str, who: &str, emoji: &str, name: &str) {
        self.change(id, |message| {
            let Some(at) = message.reactions.iter().position(|one| one.emoji == emoji) else {
                message.reactions.push(Given {
                    emoji: emoji.to_owned(),
                    name: name.to_owned(),
                    by: vec![who.to_owned()],
                });
                return;
            };
            let by = &mut message.reactions[at].by;
            match by.iter().position(|one| one == who) {
                Some(given) => drop(by.remove(given)),
                None => by.push(who.to_owned()),
            }
            if by.is_empty() {
                message.reactions.remove(at);
            }
        });
    }

    /// The starred conversations, in the reader's order.
    pub fn starred(&self) -> Vec<&Channel> {
        let mut starred: Vec<_> = self.channels.rows().iter().filter(|one| one.star.is_some()).collect();
        starred.sort_by_key(|one| one.star);
        starred
    }

    /// The conversations without a star, the direct ones or the channels, in the reader's order.
    pub fn plain(&self, direct: bool) -> Vec<&Channel> {
        let plain = |one: &&Channel| one.star.is_none() && one.direct() == direct;
        let mut rows: Vec<_> = self.channels.rows().iter().filter(plain).collect();
        rows.sort_by_key(|one| one.place);
        rows
    }

    /// Stars a conversation at the end of the starred, or takes its star away.
    pub fn toggle_star(&mut self, id: &str) {
        let last = self.channels.rows().iter().filter_map(|one| one.star).max();
        self.change_channel(id, |one| {
            one.star = match one.star {
                Some(_) => None,
                None => Some(last.map_or(0, |last| last + 1)),
            };
        });
    }

    /// Moves a starred conversation to another place among them.
    pub fn move_star(&mut self, from: usize, to: usize) {
        for (place, id) in moved(&self.starred(), from, to).into_iter().enumerate() {
            self.change_channel(&id, |one| one.star = Some(place as i64));
        }
    }

    /// Moves a channel to another place among those without a star.
    pub fn move_channel(&mut self, from: usize, to: usize) {
        let rows = self.plain(false);
        let first = rows.first().map_or(0, |one| one.place);
        for (place, id) in (first..).zip(moved(&rows, from, to)) {
            self.change_channel(&id, |one| one.place = place);
        }
    }

    /// Makes a channel everyone is in, after the others.
    pub fn add_channel(&mut self, name: &str, now: i64) {
        let rows = self.channels.rows().iter().filter(|one| !one.direct());
        let last = rows.map(|one| one.place).max().unwrap_or(0);
        let channel = Channel {
            id: name.to_owned(),
            name: name.to_owned(),
            kind: Kind::Channel,
            topic: String::new(),
            members: PEOPLE.iter().map(|person| person.id.to_owned()).collect(),
            star: None,
            place: last + 1,
            read: now,
            muted: false,
            created: now,
        };
        self.channels.insert([channel]).ok();
    }

    /// Everything read up to `now`.
    pub fn read_all(&mut self, now: i64) {
        let ids: Vec<String> = self.channels.rows().iter().map(|one| one.id.clone()).collect();
        for id in ids {
            self.change_channel(&id, |one| one.read = now);
        }
    }
}

/// What is wrong with a new channel's name, beside those there are.
pub fn refuses(channels: &[Channel], name: &str) -> Option<String> {
    let fits = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    let whole = name.chars().all(|c| fits(c) || c == '-') && name.starts_with(fits);
    if !whole || !(2..=40).contains(&name.len()) {
        let rule = "Use 2 to 40 lower-case letters, digits and dashes, starting with a letter or a digit.";
        return Some(rule.to_owned());
    }
    let taken = channels.iter().any(|one| one.name == name || one.id == name);
    taken.then(|| format!("#{name} is taken."))
}

/// The ids in the order they have once the one at `from` is at `to`.
fn moved(rows: &[&Channel], from: usize, to: usize) -> Vec<String> {
    let mut ids: Vec<String> = rows.iter().map(|one| one.id.clone()).collect();
    if from < ids.len() {
        let id = ids.remove(from);
        ids.insert(to.min(ids.len()), id);
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_794_992_400_000;

    fn names(rows: &[&Channel]) -> Vec<String> {
        rows.iter().map(|one| one.id().to_owned()).collect()
    }

    /// The figures are the web app's own at the same moment.
    #[test]
    fn unread_counts_others_and_mentions_and_every_direct_message() {
        let talks = Talks::seeded(NOW);
        let unread = |id: &str| {
            let unread = talks.unread(talks.channels.get(id).unwrap());
            (unread.messages, unread.mentions)
        };
        assert_eq!(unread("general"), (1, 0));
        assert_eq!(unread("harbor"), (3, 1));
        assert_eq!(unread("juniper"), (1, 1));
        assert_eq!(unread("larkspur"), (1, 0));
        assert_eq!(unread("nightly-export"), (1, 0));
        assert_eq!(unread("on-call"), (0, 0));
        assert_eq!(unread("dm-grace"), (1, 1), "every one names the reader");
        assert_eq!(unread("dm-linus"), (0, 0));
    }

    #[test]
    fn a_reply_stands_in_the_channel_only_when_sent_there_too() {
        let mut talks = Talks::seeded(NOW);
        let before = talks.column("harbor").len();
        let reply = |also| Message {
            channel: "harbor".into(),
            author: "linus".into(),
            at: NOW,
            parent: Some("m-harbor-starter".into()),
            also,
            ..Message::default()
        };
        talks.post(reply(false));
        assert_eq!(talks.column("harbor").len(), before);
        talks.post(reply(true));
        assert_eq!(talks.column("harbor").len(), before + 1);
        assert_eq!(talks.replies("m-harbor-starter").len(), 6);
    }

    #[test]
    fn my_threads_are_those_i_am_in() {
        let mut talks = Talks::seeded(NOW);
        let threads = talks.my_threads();
        assert_eq!(threads.len(), 1);
        assert_eq!(threads[0].fresh(0), 3, "not the reader's own reply");
        assert_eq!(threads[0].fresh(NOW - 160 * 60_000), 1);
        talks.remove("m-harbor-starter");
        assert!(talks.my_threads().is_empty());
        assert!(talks.said().all(|message| message.parent.is_none()));
    }

    #[test]
    fn a_reaction_is_given_and_taken_back() {
        let mut talks = Talks::seeded(NOW);
        let id = talks.column("dm-linus")[0].id.clone();
        talks.toggle_reaction(&id, ME, "x", "eks");
        talks.toggle_reaction(&id, "linus", "x", "eks");
        assert_eq!(talks.messages.get(&id).unwrap().reactions[0].by, [ME, "linus"]);
        talks.toggle_reaction(&id, ME, "x", "eks");
        talks.toggle_reaction(&id, "linus", "x", "eks");
        assert!(talks.messages.get(&id).unwrap().reactions.is_empty());
    }

    #[test]
    fn stars_and_channels_keep_the_readers_order() {
        let mut talks = Talks::seeded(NOW);
        assert_eq!(names(&talks.starred()), ["harbor", "on-call"]);
        talks.toggle_star("general");
        talks.move_star(2, 0);
        assert_eq!(names(&talks.starred()), ["general", "harbor", "on-call"]);
        talks.toggle_star("harbor");
        assert_eq!(names(&talks.starred()), ["general", "on-call"]);
        assert_eq!(
            names(&talks.plain(false)),
            ["harbor", "juniper", "larkspur", "nightly-export"]
        );
        talks.move_channel(0, 2);
        assert_eq!(
            names(&talks.plain(false)),
            ["juniper", "larkspur", "harbor", "nightly-export"]
        );
    }

    #[test]
    fn a_new_channels_name_is_checked() {
        let mut talks = Talks::seeded(NOW);
        for name in ["a", "-ab", "Larkspur", "with space", "blåbær", &"a".repeat(41)] {
            assert!(
                refuses(talks.channels.rows(), name).is_some_and(|why| why.starts_with("Use 2")),
                "{name}"
            );
        }
        assert_eq!(
            refuses(talks.channels.rows(), "harbor").as_deref(),
            Some("#harbor is taken.")
        );
        assert_eq!(refuses(talks.channels.rows(), "larkspur-launch"), None);
        talks.add_channel("larkspur-launch", NOW);
        assert_eq!(talks.plain(false).last().unwrap().place, 6);
        assert!(refuses(talks.channels.rows(), "larkspur-launch").is_some());
    }
}

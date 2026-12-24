//! What the mail is made of: people, letters, conversations, drafts, and the views that list them.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use sokkel_gpui::{Address, FileKind};
use tidevann_shared::backend::Row;
use tidevann_shared::clips::SceneKind;

/// The reader: every letter from this address is one the reader sent.
pub const ME: &str = "ada@example.org";

/// The people and the services that write to the reader, by address and name.
pub const PEOPLE: [(&str, &str); 6] = [
    (ME, "Ada"),
    ("grace@example.org", "Grace"),
    ("linus@example.org", "Linus"),
    ("margaret@example.org", "Margaret"),
    ("scheduler@tidevann.example.org", "Tidevann scheduler"),
    ("digest@tidevann.example.org", "Tidevann digest"),
];

/// The people who answer mail, as against the services that only send it.
const WRITERS: [&str; 3] = ["grace@example.org", "linus@example.org", "margaret@example.org"];

/// The labels a conversation can wear, each with the key of its dot's color.
pub const LABELS: [(&str, &str); 4] = [
    ("harbor", "kind-blue"),
    ("juniper", "kind-green"),
    ("larkspur", "kind-violet"),
    ("alerts", "kind-pink"),
];

fn known(address: &str) -> Option<&'static str> {
    PEOPLE.iter().find(|(one, _)| *one == address).map(|(_, name)| *name)
}

/// The person's name, or the address itself.
pub fn name_of(address: &str) -> &str {
    known(address).unwrap_or(address)
}

/// The first of a letter's recipients who answers mail.
pub fn answerer_of(to: &[String]) -> Option<&String> {
    to.iter().find(|address| WRITERS.contains(&address.as_str()))
}

/// Someone a draft goes to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recipient {
    pub address: String,
    pub name: Option<String>,
}

impl Recipient {
    pub fn new(address: &str) -> Self {
        Self {
            address: address.to_owned(),
            name: known(address).map(str::to_owned),
        }
    }

    pub fn shown(&self) -> &str {
        self.name.as_ref().unwrap_or(&self.address)
    }
}

impl From<&Address> for Recipient {
    fn from(from: &Address) -> Self {
        Self {
            address: from.address.to_string(),
            name: from.name.as_ref().map(ToString::to_string),
        }
    }
}

impl From<&Recipient> for Address {
    fn from(from: &Recipient) -> Self {
        Self {
            address: from.address.clone().into(),
            name: from.name.clone().map(Into::into),
        }
    }
}

/// A picture drawn from one of the shared scenes rather than kept as a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Scene {
    pub kind: Drawn,
    pub hue: u16,
    pub accent: u16,
    pub seed: u32,
}

/// The scenes the mail's pictures are of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Drawn {
    Tide,
    Lighthouse,
    Islands,
    Peaks,
}

impl From<Drawn> for SceneKind {
    fn from(from: Drawn) -> Self {
        match from {
            Drawn::Tide => Self::Tide,
            Drawn::Lighthouse => Self::Lighthouse,
            Drawn::Islands => Self::Islands,
            Drawn::Peaks => Self::Peaks,
        }
    }
}

/// What a file that came with a letter holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Held {
    /// A table, JSON or text.
    Text(String),
    Scene(Scene),
    /// A file of the reader's own that is not text, where it stands on the disk.
    File(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailFile {
    pub id: String,
    pub name: String,
    /// In bytes.
    pub size: u64,
    pub held: Held,
}

impl MailFile {
    pub fn text(id: &str, name: &str, text: &str) -> Self {
        Self {
            id: id.to_owned(),
            name: name.to_owned(),
            size: text.len() as u64,
            held: Held::Text(text.to_owned()),
        }
    }

    pub fn scene(id: &str, name: &str, size: u64, scene: Scene) -> Self {
        Self {
            id: id.to_owned(),
            name: name.to_owned(),
            size,
            held: Held::Scene(scene),
        }
    }

    pub fn kind(&self) -> FileKind {
        FileKind::of(&self.name)
    }

    /// The text of one that can be read in the app.
    pub fn read(&self) -> Option<&str> {
        match &self.held {
            Held::Text(text) => Some(text),
            _ => None,
        }
    }

    /// The short fact under its name: `CSV, 312 B`.
    pub fn detail(&self) -> String {
        let kind = match self.kind() {
            FileKind::Image => "Image",
            FileKind::Table => "CSV",
            FileKind::Json => "JSON",
            FileKind::Text => "Text",
            FileKind::Code => "Code",
            FileKind::Pdf => "PDF",
            FileKind::Archive => "Archive",
            _ => "File",
        };
        format!("{kind}, {}", size_of(self.size))
    }
}

fn size_of(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", (bytes + 512) / 1024),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

/// One letter in a conversation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Letter {
    /// Its own within its conversation.
    pub id: String,
    pub from: String,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    /// When it was sent, in milliseconds since the epoch.
    pub at: i64,
    /// In markdown.
    pub body: String,
    pub files: Vec<MailFile>,
}

/// Where a conversation is kept: the inbox, the archive, the trash, or among sent mail alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Folder {
    Inbox,
    Archive,
    Trash,
    Sent,
}

/// Someone who will answer a conversation, and when.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplyDue {
    pub from: String,
    pub at: i64,
}

/// A conversation: its letters, where it is kept, and what the reader has marked on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    pub id: String,
    pub subject: String,
    pub letters: Vec<Letter>,
    pub folder: Folder,
    pub unread: bool,
    pub starred: bool,
    pub labels: Vec<String>,
    /// When it was last active, which orders the lists.
    pub at: i64,
    /// Out of the inbox until this moment, then back in it, unread.
    pub snoozed_until: Option<i64>,
    pub reply_due: Option<ReplyDue>,
}

impl Row for Thread {
    fn id(&self) -> &str {
        &self.id
    }
}

impl Thread {
    pub fn last(&self) -> &Letter {
        self.letters.last().expect("a conversation has a letter")
    }

    pub fn snoozed(&self, now: i64) -> bool {
        self.snoozed_until.is_some_and(|until| until > now)
    }

    /// Whether it belongs in a view at this moment.
    pub fn in_view(&self, view: &View, now: i64) -> bool {
        let trash = self.folder == Folder::Trash;
        match view {
            View::Label(label) => self.labels.contains(label) && !trash && !self.snoozed(now),
            View::Mailbox(Mailbox::Inbox) => self.folder == Folder::Inbox && !self.snoozed(now),
            View::Mailbox(Mailbox::Starred) => self.starred && !trash,
            View::Mailbox(Mailbox::Snoozed) => self.snoozed(now) && !trash,
            View::Mailbox(Mailbox::Sent) => self.letters.iter().any(|letter| letter.from == ME) && !trash,
            View::Mailbox(Mailbox::Archive) => self.folder == Folder::Archive && !self.snoozed(now),
            View::Mailbox(Mailbox::Trash) => trash,
            View::Mailbox(Mailbox::Drafts) => false,
        }
    }

    /// Who it is with, as its row says: the others in it, or whom it went to in the sent mail.
    pub fn party(&self, sent: bool) -> String {
        let mut names: Vec<&str> = Vec::new();
        let mut add = |name| {
            if !names.contains(&name) {
                names.push(name);
            }
        };
        if !sent {
            for letter in &self.letters {
                add(if letter.from == ME { "me" } else { name_of(&letter.from) });
            }
            return names.join(", ");
        }
        for letter in &self.letters {
            let with = match letter.from == ME {
                true => &letter.to[..],
                false => std::slice::from_ref(&letter.from),
            };
            with.iter().filter(|one| *one != ME).for_each(|one| add(name_of(one)));
        }
        format!("To: {}", names.join(", "))
    }
}

/// What a draft was started as.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DraftMode {
    New,
    Reply,
    All,
    Forward,
}

impl DraftMode {
    pub fn title(self) -> &'static str {
        match self {
            Self::New => "New message",
            Self::Reply => "Reply",
            Self::All => "Reply all",
            Self::Forward => "Forward",
        }
    }
}

/// A letter being written, kept as it is typed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub id: String,
    /// The conversation it answers or forwards from.
    pub thread: Option<String>,
    pub mode: DraftMode,
    pub to: Vec<Recipient>,
    pub cc: Vec<Recipient>,
    pub subject: String,
    pub body: String,
    pub files: Vec<MailFile>,
    /// When it was last changed.
    pub at: i64,
    /// Sent, and going out at this moment unless the send is undone.
    pub send_at: Option<i64>,
}

impl Row for Draft {
    fn id(&self) -> &str {
        &self.id
    }
}

impl Draft {
    /// Whether it holds anything worth keeping.
    pub fn written(&self) -> bool {
        !(self.to.is_empty()
            && self.cc.is_empty()
            && self.files.is_empty()
            && self.subject.trim().is_empty()
            && self.body.trim().is_empty())
    }
}

/// The mailboxes, in the rail's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mailbox {
    Inbox,
    Starred,
    Snoozed,
    Sent,
    Drafts,
    Archive,
    Trash,
}

impl Mailbox {
    pub const ALL: [Self; 7] = [
        Self::Inbox,
        Self::Starred,
        Self::Snoozed,
        Self::Sent,
        Self::Drafts,
        Self::Archive,
        Self::Trash,
    ];

    /// Its part of the address.
    pub fn id(self) -> &'static str {
        match self {
            Self::Inbox => "inbox",
            Self::Starred => "starred",
            Self::Snoozed => "snoozed",
            Self::Sent => "sent",
            Self::Drafts => "drafts",
            Self::Archive => "archive",
            Self::Trash => "trash",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Inbox => "Inbox",
            Self::Starred => "Starred",
            Self::Snoozed => "Snoozed",
            Self::Sent => "Sent",
            Self::Drafts => "Drafts",
            Self::Archive => "Archive",
            Self::Trash => "Trash",
        }
    }
}

/// What a list shows: a mailbox, or every conversation wearing a label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum View {
    Mailbox(Mailbox),
    Label(String),
}

impl View {
    pub fn is(&self, mailbox: Mailbox) -> bool {
        *self == Self::Mailbox(mailbox)
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Mailbox(mailbox) => mailbox.name(),
            Self::Label(label) => label,
        }
    }

    /// Its address, and that of a conversation open in it.
    pub fn path(&self, open: Option<&str>) -> String {
        let base = match self {
            Self::Mailbox(mailbox) => mailbox.id().to_owned(),
            Self::Label(label) => format!("label/{label}"),
        };
        match open {
            Some(open) => format!("{base}/{open}"),
            None => base,
        }
    }

    /// The view an address names and the conversation open in it; none for one that names no view.
    pub fn at(path: &[String]) -> Option<(Self, Option<&str>)> {
        let parts: Vec<&str> = path.iter().map(String::as_str).collect();
        let (view, open) = match parts[..] {
            [] => return Some((Self::Mailbox(Mailbox::Inbox), None)),
            ["label", label] => (label, None),
            ["label", label, open] => (label, Some(open)),
            ["drafts", _] => return None,
            [first] | [first, _] => {
                let mailbox = Mailbox::ALL.into_iter().find(|mailbox| mailbox.id() == first)?;
                return Some((Self::Mailbox(mailbox), parts.get(1).copied()));
            }
            _ => return None,
        };
        let known = LABELS.iter().any(|(label, _)| *label == view);
        known.then(|| (Self::Label(view.to_owned()), open))
    }
}

/// What the search and the filters keep.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filters {
    pub from: Vec<String>,
    pub labels: Vec<String>,
    pub attachments: bool,
    pub state: Option<State>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Unread,
    Read,
    Starred,
}

impl State {
    pub const ALL: [(Self, &'static str); 3] = [
        (Self::Unread, "Unread"),
        (Self::Read, "Read"),
        (Self::Starred, "Starred"),
    ];
}

impl Filters {
    pub fn any(&self) -> bool {
        *self != Self::default()
    }

    /// Whether a conversation is among what `query` finds and the filters keep.
    pub fn keep(&self, thread: &Thread, query: &str) -> bool {
        let term = query.trim().to_lowercase();
        let has = |text: &str| text.to_lowercase().contains(&term);
        let letters = &thread.letters;
        (has(&thread.subject)
            || letters.iter().any(|letter| {
                has(&letter.body)
                    || has(name_of(&letter.from))
                    || has(&letter.from)
                    || letter.files.iter().any(|file| has(&file.name))
            }))
            && (self.from.is_empty() || letters.iter().any(|letter| self.from.contains(&letter.from)))
            && (self.labels.is_empty() || self.labels.iter().any(|label| thread.labels.contains(label)))
            && (!self.attachments || letters.iter().any(|letter| !letter.files.is_empty()))
            && self.state.is_none_or(|state| match state {
                State::Unread => thread.unread,
                State::Read => !thread.unread,
                State::Starred => thread.starred,
            })
    }
}

/// How mail is read and written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Put under every new letter, reply and forward.
    pub signature: String,
    /// Each conversation on one line of the list, not on three.
    pub compact: bool,
    pub pane: Pane,
    /// How many seconds a sent letter waits, while its send can be undone.
    pub undo: u32,
    /// Whether an open conversation is marked read.
    pub mark_read: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            signature: "Ada\nTidevann, harbor team".to_owned(),
            compact: false,
            pane: Pane::Right,
            undo: 10,
            mark_read: true,
        }
    }
}

/// Where an open conversation is read: beside the list, under it, or in its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pane {
    Right,
    Below,
    Off,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::seed;

    const NOW: i64 = 1_794_992_400_000;

    fn thread(id: &str) -> Thread {
        let mut threads = seed::threads(NOW).into_iter();
        threads.find(|thread| thread.id == id).expect("a seeded conversation")
    }

    fn view(path: &str) -> Option<(View, Option<String>)> {
        let path: Vec<String> = path
            .split('/')
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect();
        View::at(&path).map(|(view, open)| (view, open.map(str::to_owned)))
    }

    #[test]
    fn an_address_names_a_view_and_what_is_open_in_it() {
        assert_eq!(view(""), Some((View::Mailbox(Mailbox::Inbox), None)));
        assert_eq!(
            view("sent/limits"),
            Some((View::Mailbox(Mailbox::Sent), Some("limits".into())))
        );
        let label = View::Label("harbor".into());
        assert_eq!(view("label/harbor"), Some((label.clone(), None)));
        assert_eq!(view(&label.path(Some("site"))), Some((label, Some("site".into()))));
        for nowhere in [
            "label",
            "label/quay",
            "label/harbor/a/b",
            "drafts/draft-notes",
            "inbox/a/b",
            "outbox",
        ] {
            assert_eq!(view(nowhere), None, "{nowhere}");
        }
    }

    #[test]
    fn a_conversation_is_listed_where_it_is_kept() {
        let views = |thread: &Thread| {
            let views = Mailbox::ALL.map(View::Mailbox);
            let kept = views.iter().filter(|view| thread.in_view(view, NOW));
            kept.map(|view| view.name().to_owned()).collect::<Vec<_>>()
        };
        let mut launch = thread("launch");
        let label = View::Label("harbor".into());
        assert_eq!(views(&launch), ["Inbox", "Starred"]);
        assert!(launch.in_view(&label, NOW));
        launch.snoozed_until = Some(NOW + 1);
        assert_eq!(views(&launch), ["Starred", "Snoozed"]);
        assert!(!launch.in_view(&label, NOW));
        (launch.snoozed_until, launch.folder) = (None, Folder::Trash);
        assert_eq!(views(&launch), ["Trash"]);
        assert!(!launch.in_view(&label, NOW));
        assert_eq!(views(&thread("limits")), ["Sent"]);
        assert_eq!(views(&thread("orders")), ["Inbox", "Sent"]);
        assert_eq!(views(&thread("sync")), ["Archive"]);
    }

    #[test]
    fn a_row_says_who_a_conversation_is_with() {
        assert_eq!(thread("launch").party(false), "Grace, Linus, Margaret");
        assert_eq!(thread("index").party(false), "me, Linus");
        assert_eq!(thread("index").party(true), "To: Linus");
        assert_eq!(thread("orders").party(true), "To: Grace");
    }

    #[test]
    fn the_search_and_the_filters_keep_what_all_of_them_find() {
        let found = |filters: &Filters, query: &str| {
            let threads = seed::threads(NOW).into_iter();
            threads
                .filter(|thread| filters.keep(thread, query))
                .map(|thread| thread.id)
                .collect::<Vec<_>>()
        };
        let none = Filters::default();
        assert_eq!(found(&none, " BREAKWATER "), ["site"]);
        assert_eq!(found(&none, "rebuild-index.json"), ["index"], "a file's name");
        assert_eq!(found(&none, "scheduler@"), ["export-failed"], "an address");
        let files = Filters {
            attachments: true,
            from: vec!["grace@example.org".into()],
            ..Filters::default()
        };
        assert_eq!(found(&files, ""), ["launch", "orders"]);
        let labels = Filters {
            labels: vec!["harbor".into(), "alerts".into()],
            state: Some(State::Unread),
            ..Filters::default()
        };
        assert_eq!(found(&labels, ""), ["launch", "export-failed"]);
        let starred = Filters {
            state: Some(State::Starred),
            ..Filters::default()
        };
        assert_eq!(found(&starred, ""), ["launch", "review"]);
    }

    #[test]
    fn a_file_says_its_kind_and_size() {
        let detail = |name: &str, size| {
            let scene = Scene {
                kind: Drawn::Tide,
                hue: 0,
                accent: 0,
                seed: 0,
            };
            MailFile::scene("a", name, size, scene).detail()
        };
        assert_eq!(detail("rows.csv", 312), "CSV, 312 B");
        assert_eq!(detail("quay.jpg", 412_000), "Image, 402 KB");
        assert_eq!(detail("visit.zip", 3_250_586), "Archive, 3.1 MB");
        assert_eq!(detail("notes", 1024), "File, 1 KB");
    }
}

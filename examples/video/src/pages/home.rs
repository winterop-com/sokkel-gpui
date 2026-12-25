//! Videos picked for the viewer, under chips that narrow them to a topic, to the channels they
//! follow, or to what they left halfway.

use gpui::{Div, SharedString, prelude::*};
use sokkel_gpui::{Button, ChipBar, ControlSize, Empty};

use crate::app::{Hand, VideoSite};
use crate::catalog::{Topic, Video};
use crate::data::Keeps;
use crate::next;
use crate::parts::page;

/// How new a video is to be recently uploaded, in days.
const RECENT: i64 = 14;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Chip {
    #[default]
    All,
    Following,
    Continue,
    Recent,
    Topic(Topic),
}

impl Chip {
    pub fn each() -> impl Iterator<Item = Self> {
        [Self::All, Self::Following, Self::Continue, Self::Recent]
            .into_iter()
            .chain(Topic::ALL.map(Self::Topic))
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Following => "following",
            Self::Continue => "continue",
            Self::Recent => "recent",
            Self::Topic(topic) => topic.id(),
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Following => "Following",
            Self::Continue => "Continue watching",
            Self::Recent => "Recently uploaded",
            Self::Topic(topic) => topic.word(),
        }
    }

    /// What to say where it finds nothing.
    fn nothing(self) -> &'static str {
        match self {
            Self::All => "Nothing here yet.",
            Self::Following => "Follow a channel and its videos land here.",
            Self::Continue => "Videos you started and did not finish land here, ready to pick up where you stopped.",
            Self::Recent => "Nothing was put up in the last two weeks.",
            Self::Topic(_) => "No videos on this topic yet.",
        }
    }

    pub fn holds(self, video: &Video, keeps: &Keeps) -> bool {
        match self {
            Self::All => true,
            Self::Following => keeps.follows(video.channel()),
            Self::Continue => keeps.seen(video).is_some_and(|row| !row.finished && row.position > 0.0),
            Self::Recent => video.days <= RECENT,
            Self::Topic(topic) => video.topic == topic,
        }
    }
}

pub fn draw(app: &VideoSite, hand: &Hand) -> Div {
    let chosen = app.open.chip;
    let chips = Chip::each().map(|chip| (chip.key(), chip.word()));
    let chips =
        ChipBar::new("topics", "Topics", chips, chosen.key()).on_change(hand.hear(|app, to: &SharedString, _, _| {
            app.open.chip = Chip::each().find(|chip| *to == chip.key()).unwrap_or_default()
        }));
    let shown: Vec<_> = next::picked()
        .into_iter()
        .filter(|video| chosen.holds(video, &app.keeps))
        .collect();
    let page = page().child(chips);
    if !shown.is_empty() {
        return page.child(app.grid("Videos", shown, hand));
    }
    let all = Button::new("all", "Show all")
        .outline()
        .size(ControlSize::Sm)
        .on_click(hand.press(|app, _, _| app.open.chip = Chip::All));
    page.child(
        Empty::new("nothing", "Nothing to show")
            .description(chosen.nothing())
            .action(all),
    )
}

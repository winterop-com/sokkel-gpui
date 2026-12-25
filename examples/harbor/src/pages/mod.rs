//! The pages, and the choices several of them draw.

pub mod log;
pub mod tasks;
pub mod watch;
pub mod zones;

use gpui::SharedString;
use sokkel_gpui::{Icon, Segment, Segmented, icons};
use tidevann_shared::Demo as _;

use crate::app::{Hand, Harbor};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Watch,
    Tasks,
    Zones,
    Log,
}

impl Page {
    pub const ALL: [Self; 4] = [Self::Watch, Self::Tasks, Self::Zones, Self::Log];

    pub fn id(self) -> &'static str {
        match self {
            Self::Watch => "watch",
            Self::Tasks => "tasks",
            Self::Zones => "zones",
            Self::Log => "log",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Watch => "Watch",
            Self::Tasks => "Tasks",
            Self::Zones => "Zones",
            Self::Log => "Log",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Watch => icons::RADAR,
            Self::Tasks => icons::LIST_CHECKS,
            Self::Zones => icons::HEXAGON,
            Self::Log => icons::SCROLL_TEXT,
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Watch => "The tracks on the map",
            Self::Tasks => "Investigate, follow, report",
            Self::Zones => "The areas the watch keeps",
            Self::Log => "What happened, and who did what",
        }
    }
}

impl Harbor {
    /// The page the address names, the watch at the app's own; none where it names nothing.
    pub fn page(&self) -> Option<Page> {
        match self.frame().page() {
            "" => Some(Page::Watch),
            name => Page::ALL.into_iter().find(|page| page.id() == name),
        }
    }
}

/// A few choices beside each other: each value and how it is written, and what the one pressed sets.
pub fn choose<T: Copy + PartialEq + 'static>(
    id: &'static str,
    label: &'static str,
    options: impl IntoIterator<Item = (T, Segment)>,
    chosen: T,
    put: impl Fn(&mut Harbor, T, &mut gpui::Context<Harbor>) + 'static,
    hand: &Hand,
) -> Segmented {
    let (values, segments): (Vec<T>, Vec<Segment>) = options.into_iter().unzip();
    let chosen = values.iter().position(|value| *value == chosen);
    Segmented::new(id, label, segments)
        .value(chosen.map(|at| SharedString::from(at.to_string())))
        .on_change(hand.hear(move |app, at: &SharedString, _, cx| {
            if let Some(value) = at.parse().ok().and_then(|at: usize| values.get(at)) {
                put(app, *value, cx);
            }
        }))
}

/// The choices of [`choose`], each a value and its label.
pub fn segments<T>(options: impl IntoIterator<Item = (T, &'static str)>) -> Vec<(T, Segment)> {
    let options = options.into_iter().enumerate();
    options
        .map(|(at, (value, label))| (value, Segment::new(at.to_string(), label)))
        .collect()
}

/// The choices of [`choose`], each a value, its label and how many it holds.
pub fn counted<T>(options: impl IntoIterator<Item = (T, &'static str, usize)>) -> Vec<(T, Segment)> {
    let options = options.into_iter().enumerate();
    options
        .map(|(at, (value, label, count))| (value, Segment::new(at.to_string(), label).count(count)))
        .collect()
}

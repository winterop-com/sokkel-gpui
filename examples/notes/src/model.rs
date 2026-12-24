//! What the vault holds, as the web's `model.ts`: folders, the notes in them, the reader's own
//! settings, and the words days and names are said in.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use sokkel_gpui::{Day, EditPreviewView};

pub const HOUR: i64 = 60 * 60_000;
pub const DAY: i64 = 24 * HOUR;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: String,
    pub name: String,
    /// The folder it sits in, or none at the top of the vault.
    pub parent: Option<String>,
    /// Its place among the folders beside it, in the reader's own order.
    pub rank: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    /// The note's name, which `[[links]]` name it by; no two notes share one, in any case.
    pub title: String,
    pub folder: Option<String>,
    /// The note as markdown.
    pub body: String,
    /// When it was made and last changed, as milliseconds since 1970.
    pub created: i64,
    pub updated: i64,
    /// The day a daily note is for, `YYYY-MM-DD`.
    pub day: Option<String>,
    /// Its place among the notes beside it, in the reader's own order.
    pub rank: Option<i64>,
}

/// The editor's text size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FontSize {
    Sm,
    #[default]
    Md,
    Lg,
}

/// How the vault orders each folder: by name, or in the order the reader drags things into.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Order {
    Name,
    #[default]
    Manual,
}

/// What a note shows: the editor, its preview, or both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum View {
    Edit,
    #[default]
    Both,
    Read,
}

impl View {
    pub const ALL: [(View, &str); 3] = [(View::Edit, "Edit"), (View::Both, "Both"), (View::Read, "Read")];

    /// The view after this one, as the shortcut goes through them.
    pub fn next(self) -> Self {
        match self {
            View::Edit => View::Both,
            View::Both => View::Read,
            View::Read => View::Edit,
        }
    }

    pub fn label(self) -> &'static str {
        Self::ALL
            .iter()
            .find(|(view, _)| *view == self)
            .map_or("", |(_, label)| label)
    }

    pub fn panes(self) -> EditPreviewView {
        match self {
            View::Edit => EditPreviewView::Edit,
            View::Both => EditPreviewView::Both,
            View::Read => EditPreviewView::Preview,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub font_size: FontSize,
    /// Long lines fold at the editor's edge.
    pub wrap: bool,
    pub line_numbers: bool,
    /// What a note opens in.
    pub default_view: View,
    /// What each open note shows now, by its id.
    pub views: BTreeMap<String, View>,
    /// The notes open as tabs, in order, and the one shown.
    pub tabs: Vec<String>,
    pub active: Option<String>,
    /// The notes opened most lately, newest first.
    pub recent: Vec<String>,
    /// Whether the panel of links and the outline shows beside a note.
    pub panel: bool,
    /// The folder daily notes go in, and the text a new one starts from.
    pub daily_folder: Option<String>,
    pub template: String,
    /// Whether the graph shows the notes with no link.
    pub orphans: bool,
    pub order: Order,
    /// Whether a note's page shows its frontmatter properties.
    pub properties: bool,
}

/// The text a new daily note starts from.
pub const TEMPLATE: &str = "# {{date}}\n\n## Plan\n\n- [ ]\n\n## Log\n\n## Notes\n\n#journal\n";

impl Default for Prefs {
    fn default() -> Self {
        Self {
            font_size: FontSize::Md,
            wrap: true,
            line_numbers: false,
            default_view: View::Both,
            views: BTreeMap::new(),
            tabs: Vec::new(),
            active: None,
            recent: Vec::new(),
            panel: true,
            daily_folder: Some("daily".to_owned()),
            template: TEMPLATE.to_owned(),
            orphans: true,
            order: Order::Manual,
            properties: false,
        }
    }
}

/// How many notes the recent list keeps.
pub const RECENT: usize = 12;

const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// A day written out for a reader: Wednesday, 18 November 2026.
pub fn long_day(day: Day) -> String {
    let (year, _, date) = day.ymd();
    let long = day.long();
    let month = long.split(' ').next().unwrap_or_default();
    format!("{}, {date} {month} {year}", WEEKDAYS[day.weekday() as usize])
}

/// A daily note's text from the template, with `{{date}}` and `{{long}}` filled in for the day.
pub fn from_template(template: &str, day: Day) -> String {
    template
        .replace("{{date}}", &day.to_string())
        .replace("{{long}}", &long_day(day))
}

/// How many words a text holds: the runs between spaces holding a letter or a digit.
pub fn word_count(text: &str) -> usize {
    text.split_whitespace()
        .filter(|word| word.contains(char::is_alphanumeric))
        .count()
}

/// A name for a note or a folder that none of `taken` has, in any case: the name, or the name and a
/// number.
pub fn free_name(name: &str, taken: &[&str]) -> String {
    let lower: HashSet<String> = taken.iter().map(|one| one.to_lowercase()).collect();
    std::iter::once(name.to_owned())
        .chain((2..).map(|count| format!("{name} {count}")))
        .find(|next| !lower.contains(&next.to_lowercase()))
        .unwrap_or_default()
}

/// Why a name cannot be a note's, or none when it can: empty, holding a character links read, or
/// taken.
pub fn bad_title(title: &str, taken: &[&str]) -> Option<String> {
    let title = title.trim();
    if title.is_empty() {
        return Some("A note needs a name.".to_owned());
    }
    if title.contains(['[', ']', '|', '#']) {
        return Some("A name cannot hold [ ] | or #, which links read.".to_owned());
    }
    let lower = title.to_lowercase();
    let is_taken = taken.iter().any(|one| one.to_lowercase() == lower);
    is_taken.then(|| format!("A note named {title} is already in the vault."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_written_out_in_the_template() {
        let day = Day::from_ymd(2026, 11, 18);
        assert_eq!(long_day(day), "Wednesday, 18 November 2026");
        assert_eq!(
            from_template("# {{date}}\n{{long}}\n{{date}}", day),
            "# 2026-11-18\nWednesday, 18 November 2026\n2026-11-18"
        );
    }

    #[test]
    fn a_name_is_free_or_told_why_not() {
        assert_eq!(free_name("Untitled", &["untitled", "Untitled 2"]), "Untitled 3");
        assert_eq!(free_name("Ny", &[]), "Ny");
        assert_eq!(bad_title("  ", &[]).as_deref(), Some("A note needs a name."));
        assert_eq!(
            bad_title("a#b", &[]).as_deref(),
            Some("A name cannot hold [ ] | or #, which links read.")
        );
        assert_eq!(
            bad_title(" ØRET ", &["Øret"]).as_deref(),
            Some("A note named ØRET is already in the vault.")
        );
        assert_eq!(bad_title("Ada", &["Grace"]), None);
        assert_eq!(word_count("  one two \u{2014} 3 ** x-y blåbær "), 5);
    }
}

//! What the vault's notes say about each other, as the web's `vault.ts`: their links and
//! backlinks, their tags, where they sit and in what order.

use std::collections::HashMap;
use std::ops::Range;

use sokkel_gpui::wiki_links::{WikiLink, mentions_of, tags_in, wiki_links_in};
use sokkel_gpui::{Icon, TreeNode, icons};

use crate::model::{Folder, Note, Order, bad_title};
use tidevann_shared::order::locale_compare;

/// A link from one note to another, with the line it stands in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backlink {
    /// The id of the note linking.
    pub from: String,
    pub link: WikiLink,
    pub line: String,
}

/// A place a note's name is written in another note without a link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mention {
    /// The id of the note naming it.
    pub from: String,
    pub at: Range<usize>,
    pub line: String,
}

/// The vault read once: its notes and folders, and what they say about each other.
#[derive(Clone, Debug, Default)]
pub struct Vault {
    pub notes: Vec<Note>,
    pub folders: Vec<Folder>,
    by_id: HashMap<String, usize>,
    by_title: HashMap<String, usize>,
    /// The ids of the notes by name, as the palette lists them.
    in_order: Vec<String>,
    folder_by_id: HashMap<String, usize>,
    links: HashMap<String, Vec<WikiLink>>,
    backlinks: HashMap<String, Vec<Backlink>>,
    tags_of: HashMap<String, Vec<String>>,
    /// Every tag in the order it is first met, with the ids of the notes under it.
    tagged: Vec<(String, Vec<String>)>,
    tag_at: HashMap<String, usize>,
}

impl Vault {
    /// The ids of all the notes, by name.
    pub fn by_name(&self) -> &[String] {
        &self.in_order
    }

    pub fn note(&self, id: &str) -> Option<&Note> {
        self.by_id.get(id).map(|at| &self.notes[*at])
    }

    pub fn folder(&self, id: &str) -> Option<&Folder> {
        self.folder_by_id.get(id).map(|at| &self.folders[*at])
    }

    /// The note a link's name names, in any case.
    pub fn resolve(&self, target: &str) -> Option<&Note> {
        self.by_title
            .get(&target.trim().to_lowercase())
            .map(|at| &self.notes[*at])
    }

    /// A note's links out.
    pub fn links(&self, id: &str) -> &[WikiLink] {
        self.links.get(id).map_or(&[], Vec::as_slice)
    }

    /// The links into a note, one per note linking, at its first link.
    pub fn backlinks(&self, id: &str) -> &[Backlink] {
        self.backlinks.get(id).map_or(&[], Vec::as_slice)
    }

    /// A note's tags.
    pub fn tags_of(&self, id: &str) -> &[String] {
        self.tags_of.get(id).map_or(&[], Vec::as_slice)
    }

    /// The ids of the notes under a tag.
    pub fn tagged(&self, tag: &str) -> &[String] {
        self.tag_at.get(tag).map_or(&[], |at| self.tagged[*at].1.as_slice())
    }

    /// Every tag in the order it is first met, with the ids of the notes under it.
    pub fn tags(&self) -> &[(String, Vec<String>)] {
        &self.tagged
    }

    /// Why a note may not take a title; `None` when it may, or when the name is its own.
    pub fn title_refusal(&self, id: &str, title: &str) -> Option<String> {
        let note = self.note(id)?;
        if title.trim() == note.title {
            return None;
        }
        let others = self.notes.iter().filter(|other| other.id != id);
        bad_title(title, &others.map(|other| other.title.as_str()).collect::<Vec<_>>())
    }

    /// Where a note sits, in words: its folder's path, or the vault at the top of it.
    pub fn place(&self, note: &Note) -> String {
        match &note.folder {
            Some(folder) => self.path(Some(folder)),
            None => "Vault".to_owned(),
        }
    }

    /// A folder's path from the top: Projects / Services; empty at the top of the vault.
    pub fn path(&self, folder: Option<&str>) -> String {
        let mut names: Vec<&str> = Vec::new();
        let mut at = folder;
        while let Some(id) = at {
            let Some(found) = self.folder(id) else { break };
            if names.len() > 32 {
                break;
            }
            names.insert(0, &found.name);
            at = found.parent.as_deref();
        }
        names.join(" / ")
    }
}

/// The line a range of a text stands in, cut to about `room` characters around the range.
pub fn line_around(text: &str, from: usize, to: usize, room: usize) -> String {
    // As `lastIndexOf('\n', from - 1) + 1` and `indexOf('\n', to)`.
    let upto = from.max(1).min(text.len());
    let start = text
        .get(..upto)
        .and_then(|before| before.rfind('\n'))
        .map_or(0, |at| at + 1);
    let end = text
        .get(to..)
        .and_then(|after| after.find('\n'))
        .map_or(text.len(), |at| at + to);
    let line = text.get(start..end).unwrap_or("");
    let chars: Vec<char> = line.chars().collect();
    if chars.len() <= room {
        return line.trim().to_owned();
    }
    let at = text.get(start..from).map_or(0, |before| before.chars().count());
    let left = at.saturating_sub(room / 3);
    let cut: String = chars[left.min(chars.len())..(left + room).min(chars.len())]
        .iter()
        .collect();
    format!(
        "{}{}{}",
        if left > 0 { "\u{2026}" } else { "" },
        cut.trim(),
        if left + room < chars.len() { "\u{2026}" } else { "" }
    )
}

/// The vault read: each note's links and tags, the links into each, and the notes by id and name.
pub fn index_vault(notes: Vec<Note>, folders: Vec<Folder>) -> Vault {
    let mut vault = Vault {
        by_id: notes
            .iter()
            .enumerate()
            .map(|(at, note)| (note.id.clone(), at))
            .collect(),
        by_title: notes
            .iter()
            .enumerate()
            .map(|(at, note)| (note.title.to_lowercase(), at))
            .collect(),
        folder_by_id: folders
            .iter()
            .enumerate()
            .map(|(at, folder)| (folder.id.clone(), at))
            .collect(),
        ..Vault::default()
    };
    for note in &notes {
        let out = wiki_links_in(&note.body);
        for link in &out {
            let Some(to) = vault
                .by_title
                .get(&link.target.trim().to_lowercase())
                .map(|at| &notes[*at].id)
            else {
                continue;
            };
            if *to == note.id {
                continue;
            }
            let list = vault.backlinks.entry(to.clone()).or_default();
            // One entry per note linking, at its first link.
            if !list.iter().any(|one| one.from == note.id) {
                list.push(Backlink {
                    from: note.id.clone(),
                    link: link.clone(),
                    line: line_around(&note.body, link.from, link.to, 90),
                });
            }
        }
        vault.links.insert(note.id.clone(), out);
        let tags = tags_in(&note.body);
        for tag in &tags {
            match vault.tag_at.get(tag) {
                Some(at) => vault.tagged[*at].1.push(note.id.clone()),
                None => {
                    vault.tag_at.insert(tag.clone(), vault.tagged.len());
                    vault.tagged.push((tag.clone(), vec![note.id.clone()]));
                }
            }
        }
        vault.tags_of.insert(note.id.clone(), tags);
    }
    let mut in_order: Vec<&Note> = notes.iter().collect();
    in_order.sort_by(|a, b| locale_compare(&a.title, &b.title, false));
    vault.in_order = in_order.into_iter().map(|note| note.id.clone()).collect();
    vault.notes = notes;
    vault.folders = folders;
    vault
}

/// The places other notes write a note's name without linking it, one per note at its first.
pub fn unlinked_mentions(vault: &Vault, note: &Note) -> Vec<Mention> {
    vault
        .notes
        .iter()
        .filter(|other| other.id != note.id)
        .filter_map(|other| {
            let first = mentions_of(&other.body, &note.title).into_iter().next()?;
            Some(Mention {
                from: other.id.clone(),
                line: line_around(&other.body, first.start, first.end, 90),
                at: first,
            })
        })
        .collect()
}

/// Two names in reading order, numbers by their value.
fn by_name(a: &str, b: &str) -> std::cmp::Ordering {
    locale_compare(a, b, true)
}

/// Two places in the reader's own order; one without a place goes after those with one.
fn by_rank(a: Option<i64>, b: Option<i64>) -> std::cmp::Ordering {
    const LAST: i64 = 9_007_199_254_740_991;
    a.unwrap_or(LAST).cmp(&b.unwrap_or(LAST))
}

/// The folders directly in a folder (none for the top of the vault), in the vault's order.
pub fn folders_in<'a>(vault: &'a Vault, parent: Option<&str>, order: Order) -> Vec<&'a Folder> {
    let mut level: Vec<&Folder> = vault
        .folders
        .iter()
        .filter(|folder| folder.parent.as_deref() == parent)
        .collect();
    level.sort_by(|a, b| {
        let ranked = if order == Order::Manual {
            by_rank(a.rank, b.rank)
        } else {
            std::cmp::Ordering::Equal
        };
        ranked.then_with(|| by_name(&a.name, &b.name))
    });
    level
}

/// The notes directly in a folder, in the vault's order: by name with daily notes newest first, or
/// the reader's own.
pub fn notes_in<'a>(vault: &'a Vault, folder: Option<&str>, order: Order, daily: Option<&str>) -> Vec<&'a Note> {
    let newest_first = folder.is_some() && folder == daily;
    let mut level: Vec<&Note> = vault
        .notes
        .iter()
        .filter(|note| note.folder.as_deref() == folder)
        .collect();
    level.sort_by(|a, b| {
        let ranked = if order == Order::Manual {
            by_rank(a.rank, b.rank)
        } else {
            std::cmp::Ordering::Equal
        };
        ranked.then_with(|| {
            if newest_first {
                by_name(&b.title, &a.title)
            } else {
                by_name(&a.title, &b.title)
            }
        })
    });
    level
}

/// Every note in a folder and the folders under it (the whole vault for none), in the tree's
/// order: a folder's notes after its folders, and at the top the notes outside every folder last.
pub fn notes_in_order<'a>(vault: &'a Vault, top: Option<&str>, order: Order, daily: Option<&str>) -> Vec<&'a Note> {
    let mut out = Vec::new();
    for folder in folders_in(vault, top, order) {
        out.extend(notes_in_order(vault, Some(&folder.id), order, daily));
    }
    out.extend(notes_in(vault, top, order, daily));
    out
}

pub fn note_icon(note: &Note) -> Icon {
    if note.day.is_some() {
        icons::CALENDAR_DAYS
    } else {
        icons::FILE_TEXT
    }
}

/// The vault as a tree: its folders with their folders and notes, then the notes at the top. A
/// folder's node is `folder:<id>`, a note's its id.
pub fn vault_tree(vault: &Vault, daily: Option<&str>, order: Order) -> Vec<TreeNode> {
    fn level(vault: &Vault, parent: Option<&str>, daily: Option<&str>, order: Order) -> Vec<TreeNode> {
        let folders = folders_in(vault, parent, order).into_iter().map(|folder| {
            TreeNode::new(format!("folder:{}", folder.id), folder.name.clone())
                .icon(icons::FOLDER)
                .open_icon(icons::FOLDER_OPEN)
                .children(level(vault, Some(&folder.id), daily, order))
        });
        let notes = notes_in(vault, parent, order, daily)
            .into_iter()
            .map(|note| TreeNode::new(note.id.clone(), note.title.clone()).icon(note_icon(note)));
        folders.chain(notes).collect()
    }
    level(vault, None, daily, order)
}

/// The id the top of the vault stands under where a folder is picked.
pub const ROOT: &str = "~vault";

/// The folders alone as a tree, under the top of the vault (`ROOT`, called `top`), for picking where
/// a note or a folder goes.
pub fn folder_tree(vault: &Vault, top: &str, order: Order) -> Vec<TreeNode> {
    fn level(vault: &Vault, parent: Option<&str>, order: Order) -> Vec<TreeNode> {
        folders_in(vault, parent, order)
            .into_iter()
            .map(|folder| {
                TreeNode::new(folder.id.clone(), folder.name.clone())
                    .icon(icons::FOLDER)
                    .open_icon(icons::FOLDER_OPEN)
                    .children(level(vault, Some(&folder.id), order))
            })
            .collect()
    }
    vec![
        TreeNode::new(ROOT, top)
            .icon(icons::FOLDER)
            .open_icon(icons::FOLDER_OPEN)
            .children(level(vault, None, order)),
    ]
}

/// A folder and every folder under it, the folder first.
pub fn folder_and_below(vault: &Vault, id: &str) -> Vec<String> {
    let mut out = vec![id.to_owned()];
    let mut grew = true;
    while grew {
        grew = false;
        for folder in &vault.folders {
            if let Some(parent) = &folder.parent
                && out.contains(parent)
                && !out.contains(&folder.id)
            {
                out.push(folder.id.clone());
                grew = true;
            }
        }
    }
    out
}

/// A text with every link to `from` renamed to `to`, keeping a heading and the words shown.
pub fn rename_links(text: &str, from: &str, to: &str) -> String {
    let lower = from.to_lowercase();
    let mut out = String::new();
    let mut at = 0;
    for link in wiki_links_in(text) {
        if link.target.to_lowercase() != lower {
            continue;
        }
        out.push_str(&text[at..link.from]);
        out.push_str("[[");
        out.push_str(to);
        if let Some(heading) = &link.heading {
            out.push('#');
            out.push_str(heading);
        }
        if let Some(label) = &link.label {
            out.push('|');
            out.push_str(label);
        }
        out.push_str("]]");
        at = link.to;
    }
    out.push_str(&text[at..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_renamed_where_they_stand() {
        assert_eq!(
            rename_links("[[Old]] [[old#H|w]] [[Older]] [[ old ]]", "Old", "New"),
            "[[New]] [[New#H|w]] [[Older]] [[New]]"
        );
    }

    #[test]
    fn a_line_is_cut_around_what_stands_in_it() {
        assert_eq!(line_around("short line\nnext", 2, 4, 90), "short line");
        let long = format!("{} word {}", "å".repeat(200), "y".repeat(200));
        assert_eq!(
            line_around(&long, 401, 405, 90),
            format!("\u{2026}{} word {}\u{2026}", "å".repeat(29), "y".repeat(55))
        );
        let edge = format!("{}{}", "a".repeat(50), "b".repeat(80));
        assert_eq!(
            line_around(&edge, 10, 11, 90),
            format!("{}{}\u{2026}", "a".repeat(50), "b".repeat(40))
        );
    }
}

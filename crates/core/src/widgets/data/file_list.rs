//! File list (sokkel-ui `FileList`): the files and folders of a folder as rows.

use std::rc::Rc;

use gpui::{App, Div, ElementId, Role, SharedString, Window, div, prelude::*, px};

use super::{Cell, Column, RowAction, Sort, SortValue, StackPlace, Table};
use crate::numbers::file_size_in;
use crate::widgets::values::Change;
use crate::{FileKind, Icon, Tooltip, dot, locale, row, tokens, word};

/// The color of a file's mark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FileMarkTone {
    #[default]
    Accent,
    Info,
    Good,
    Warning,
    Critical,
    Muted,
}

impl FileMarkTone {
    /// The token of a dot, and of an icon's ink.
    fn tokens(self) -> (&'static str, &'static str) {
        match self {
            Self::Accent => ("primary", "primary"),
            Self::Info => ("info", "info-ink"),
            Self::Good => ("good", "good-ink"),
            Self::Warning => ("warning", "warning-ink"),
            Self::Critical => ("critical", "critical-ink"),
            Self::Muted => ("muted-foreground", "muted-foreground"),
        }
    }
}

/// One mark on a file, such as not read yet or flagged. It is a dot or an icon, and its label shows in a tooltip.
#[derive(Clone)]
pub struct FileMark {
    label: SharedString,
    tone: FileMarkTone,
    icon: Option<Icon>,
}

impl FileMark {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            tone: FileMarkTone::default(),
            icon: None,
        }
    }

    pub fn tone(mut self, tone: FileMarkTone) -> Self {
        self.tone = tone;
        self
    }

    /// An icon in place of the dot.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    fn draw(&self, at: usize, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
        let t = tokens(window, cx);
        let (fill, ink) = self.tone.tokens();
        let mark = div()
            .id(("mark", at))
            .role(Role::Image)
            .aria_label(self.label.clone())
            .flex_none()
            .map(|el| match self.icon {
                Some(icon) => el.child(icon.size(px(14.0)).ink(t.color(ink))),
                None => el.child(dot(px(8.0), t.color(fill))),
            });
        Tooltip::new(self.label.clone()).on(("mark", at), false, mark, window, cx)
    }
}

/// The marks of a file in a row, or `None` for a file without marks.
pub(super) fn marks(marks: &[FileMark], window: &mut Window, cx: &mut App) -> Option<Div> {
    let drawn: Vec<_> = marks
        .iter()
        .enumerate()
        .map(|(at, mark)| mark.draw(at, window, cx).into_any_element())
        .collect();
    (!drawn.is_empty()).then(|| row().flex_none().gap(px(4.0)).children(drawn))
}

/// A file or a folder in a list.
#[derive(Clone)]
pub struct FileEntry {
    pub id: SharedString,
    pub name: SharedString,
    pub kind: FileKind,
    /// The size in bytes. A folder has none.
    pub size: Option<u64>,
    /// The time of the last change, as the user reads it: "yesterday".
    pub modified: SharedString,
    /// The time of the last change as a number, for the sort. Without it, the sort uses the words.
    pub modified_at: Option<i64>,
    pub owner: Option<SharedString>,
    pub marks: Vec<FileMark>,
}

impl FileEntry {
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>, kind: FileKind) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            size: None,
            modified: SharedString::default(),
            modified_at: None,
            owner: None,
            marks: Vec::new(),
        }
    }

    pub fn size(mut self, bytes: u64) -> Self {
        self.size = Some(bytes);
        self
    }

    /// The time of the last change, in words, and the time for the sort.
    pub fn modified(mut self, words: impl Into<SharedString>, at: impl Into<Option<i64>>) -> Self {
        (self.modified, self.modified_at) = (words.into(), at.into());
        self
    }

    pub fn owner(mut self, owner: impl Into<SharedString>) -> Self {
        self.owner = Some(owner.into());
        self
    }

    /// Adds a mark after the name.
    pub fn mark(mut self, mark: FileMark) -> Self {
        self.marks.push(mark);
        self
    }
}

/// Gives the list the file in a row of the app's own type.
pub trait Filed: 'static {
    fn file(&self) -> &FileEntry;
}

impl Filed for FileEntry {
    fn file(&self) -> &FileEntry {
        self
    }
}

/// The list's own columns after the name. The list can also sort by them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileColumn {
    Size,
    Modified,
    Owner,
}

impl FileColumn {
    fn id(self) -> &'static str {
        match self {
            Self::Size => "size",
            Self::Modified => "modified",
            Self::Owner => "owner",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Size => "fileList.size",
            Self::Modified => "fileList.modified",
            Self::Owner => "fileList.owner",
        }
    }
}

/// What an entry sorts by under one of the listing's own columns.
fn own_value(file: &FileEntry, column: &str) -> SortValue {
    match column {
        "size" => file.size.unwrap_or(0).into(),
        "modified" => match file.modified_at {
            Some(at) => at.into(),
            None => file.modified.clone().into(),
        },
        "owner" => file.owner.clone().unwrap_or_default().into(),
        _ => file.name.clone().into(),
    }
}

/// Sorts the entries as `sort` tells, with folders before files in both directions. `own` gives the sort value of an
/// entry for a column of the app, and `None` for the list's own columns.
pub fn order_files<T: Filed>(entries: &mut [T], sort: &Sort, own: impl Fn(&T, &str) -> Option<SortValue>) {
    let up = |value: SortValue, other: SortValue, ascending| value.lower().order(&other.lower(), ascending);
    entries.sort_by(|a, b| {
        let value = |entry: &T| own(entry, &sort.column).unwrap_or_else(|| own_value(entry.file(), &sort.column));
        let (left, right) = (a.file(), b.file());
        let folder = |file: &FileEntry| file.kind == FileKind::Folder;
        folder(right)
            .cmp(&folder(left))
            .then_with(|| up(value(a), value(b), sort.ascending))
            .then_with(|| up(left.name.clone().into(), right.name.clone().into(), true))
    });
}

/// The sort after a press on a column's head: the other way round on the one it is sorted by, else
/// the column's own first way, the largest and the latest first.
fn turned(sort: Option<&Sort>, column: &SharedString) -> Sort {
    let ascending = match sort {
        Some(sort) if sort.column == *column => !sort.ascending,
        _ => !matches!(column.as_ref(), "size" | "modified"),
    };
    Sort {
        column: column.clone(),
        ascending,
    }
}

/// The files of a folder as rows, in the order that the app gives ([`order_files`]). A row has the name with the icon
/// of its kind and its marks, the size, the time of the last change and the owner. A press on a row opens it. In a
/// narrow container, a row is its name above a muted line with the other facts.
#[derive(IntoElement)]
pub struct FileList<T: Filed = FileEntry> {
    id: ElementId,
    label: SharedString,
    entries: Rc<Vec<T>>,
    sort: Option<Sort>,
    hear_sort: Option<Change<Sort>>,
    selected: Vec<SharedString>,
    select: Option<Rc<dyn Fn(&[SharedString], &mut Window, &mut App)>>,
    active: Option<SharedString>,
    open: Option<Change<T>>,
    columns: Vec<Column<T>>,
    hidden: Vec<FileColumn>,
    heads: Vec<(FileColumn, SharedString)>,
    actions: Option<Rc<dyn Fn(&T) -> Vec<RowAction>>>,
    empty: Option<SharedString>,
}

impl<T: Filed> FileList<T> {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>, entries: impl Into<Rc<Vec<T>>>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            entries: entries.into(),
            sort: None,
            hear_sort: None,
            selected: Vec::new(),
            select: None,
            active: None,
            open: None,
            columns: Vec::new(),
            hidden: Vec::new(),
            heads: Vec::new(),
            actions: None,
            empty: None,
        }
    }

    /// The order of the entries, which the heads show.
    pub fn sort(mut self, sort: impl Into<Option<Sort>>) -> Self {
        self.sort = sort.into();
        self
    }

    /// Lets the user sort from the heads. The app must sort the entries.
    pub fn on_sort(mut self, change: impl Fn(&Sort, &mut Window, &mut App) + 'static) -> Self {
        self.hear_sort = Some(Rc::new(change));
        self
    }

    pub fn selected<I: Into<SharedString>>(mut self, ids: impl IntoIterator<Item = I>) -> Self {
        self.selected = ids.into_iter().map(Into::into).collect();
        self
    }

    /// Adds a checkbox to each row. Without it, the list has no selection.
    pub fn on_select(mut self, select: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.select = Some(Rc::new(select));
        self
    }

    /// The file that is open now, as in a preview beside the list.
    pub fn active(mut self, id: impl Into<Option<SharedString>>) -> Self {
        self.active = id.into();
        self
    }

    pub fn on_open(mut self, open: impl Fn(&T, &mut Window, &mut App) + 'static) -> Self {
        self.open = Some(Rc::new(open));
        self
    }

    /// Adds a column of the app's own after the list's columns.
    pub fn column(mut self, column: Column<T>) -> Self {
        self.columns.push(column);
        self
    }

    /// Removes one of the list's own columns.
    pub fn hide(mut self, column: FileColumn) -> Self {
        self.hidden.push(column);
        self
    }

    /// Another head for one of the list's own columns: "Captured" for "Modified".
    pub fn head(mut self, column: FileColumn, words: impl Into<SharedString>) -> Self {
        self.heads.push((column, words.into()));
        self
    }

    /// The menu of a row, from its button or a right-click.
    pub fn actions(mut self, actions: impl Fn(&T) -> Vec<RowAction> + 'static) -> Self {
        self.actions = Some(Rc::new(actions));
        self
    }

    /// The text when there are no files.
    pub fn empty(mut self, words: impl Into<SharedString>) -> Self {
        self.empty = Some(words.into());
        self
    }

    fn own_columns(&self, cx: &App) -> Vec<Column<T>> {
        let sorts = self.hear_sort.is_some();
        let sorted = |column: Column<T>, id: &'static str| match sorts {
            true => column.sort(move |entry: &T| own_value(entry.file(), id)),
            false => column,
        };
        let head = |column: FileColumn| {
            let said = self.heads.iter().find(|(one, _)| *one == column);
            said.map_or_else(|| word(cx, column.word()), |(_, words)| words.clone())
        };
        let name = Column::drawn("name", word(cx, "fileList.name"), |entry: &T, window, cx| {
            let t = tokens(window, cx);
            let file = entry.file();
            let marks = marks(&file.marks, window, cx);
            Cell::element(
                row()
                    .id(file.id.clone())
                    .min_w_0()
                    .gap(px(8.0))
                    .child(file.kind.icon().size(px(16.0)).ink(file.kind.ink(&t)))
                    .child(div().min_w_0().truncate().child(file.name.clone()))
                    .children(marks),
            )
        });
        let tag = locale(cx).to_owned();
        let size = Column::new("size", head(FileColumn::Size), move |entry: &T| {
            entry
                .file()
                .size
                .map_or_else(Cell::missing, |size| Cell::text(file_size_in(size, &tag)).muted())
        });
        let modified = Column::new("modified", head(FileColumn::Modified), |entry: &T| {
            Cell::text(entry.file().modified.clone()).muted()
        });
        let owner = Column::new("owner", head(FileColumn::Owner), |entry: &T| {
            let owner = entry.file().owner.clone();
            owner.map_or_else(Cell::missing, |owner| Cell::text(owner).muted())
        });
        let shown = |column: FileColumn| !self.hidden.contains(&column);
        let listed = [
            (
                FileColumn::Size,
                size.width(px(88.0)).end().stack(StackPlace::Secondary),
            ),
            (
                FileColumn::Modified,
                modified.width(px(144.0)).stack(StackPlace::Secondary),
            ),
            (FileColumn::Owner, owner.width(px(104.0)).stack(StackPlace::None)),
        ];
        let listed = listed.into_iter().filter(|(column, _)| shown(*column));
        let name = name.share(px(192.0), 1.0).always();
        [sorted(name, "name")]
            .into_iter()
            .chain(listed.map(|(column, drawn)| sorted(drawn, column.id())))
            .collect()
    }
}

impl<T: Filed> RenderOnce for FileList<T> {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut columns = self.own_columns(cx);
        columns.extend(self.columns);
        let empty = self.empty.unwrap_or_else(|| word(cx, "fileList.empty"));
        let sort = self.sort.clone();
        Table::new(
            self.id,
            self.label,
            self.entries,
            |entry: &T| entry.file().id.clone(),
            columns,
        )
        .named(|entry| entry.file().name.clone())
        .list()
        .compact()
        .sorted_by_app()
        .sort(self.sort)
        .opened(self.active)
        .empty(empty)
        .when_some(self.hear_sort, |table, hear| {
            table.on_sort(move |to, window, cx| {
                // a head pressed a third time has no order, which a folder always has
                let column = to.as_ref().or(sort.as_ref()).map(|sort| sort.column.clone());
                if let Some(column) = column {
                    hear(&turned(sort.as_ref(), &column), window, cx);
                }
            })
        })
        .when_some(self.select, |table, select| {
            table
                .selectable()
                .selected(self.selected)
                .on_select(move |ids, window, cx| select(ids, window, cx))
        })
        .when_some(self.open, |table, open| {
            table.on_open(move |entry, window, cx| open(entry, window, cx))
        })
        .when_some(self.actions, |table, actions| {
            table.actions(move |entry| actions(entry))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(entries: &[FileEntry]) -> Vec<&str> {
        entries.iter().map(|entry| entry.name.as_ref()).collect()
    }

    #[test]
    fn folders_stay_before_files_whichever_way_they_are_sorted() {
        let file = |name: &'static str, size| FileEntry::new(name, name, FileKind::Text).size(size);
        let mut entries = vec![
            file("run-10.log", 40),
            FileEntry::new("old", "old", FileKind::Folder),
            file("Run-2.log", 900),
            file("notes.md", 40),
        ];
        let own = |_: &FileEntry, _: &str| None;
        order_files(&mut entries, &Sort::up("name"), own);
        assert_eq!(names(&entries), ["old", "notes.md", "Run-2.log", "run-10.log"]);
        order_files(&mut entries, &Sort::down("size"), own);
        assert_eq!(names(&entries), ["old", "Run-2.log", "notes.md", "run-10.log"]);
        order_files(&mut entries, &Sort::up("letters"), |file, _| {
            Some(file.name.len().into())
        });
        assert_eq!(names(&entries), ["old", "notes.md", "Run-2.log", "run-10.log"]);
    }

    #[test]
    fn a_head_sorts_its_own_first_way_and_then_the_other() {
        assert_eq!(turned(None, &"size".into()), Sort::down("size"));
        assert_eq!(turned(Some(&Sort::down("size")), &"size".into()), Sort::up("size"));
        assert_eq!(turned(Some(&Sort::down("size")), &"owner".into()), Sort::up("owner"));
    }
}

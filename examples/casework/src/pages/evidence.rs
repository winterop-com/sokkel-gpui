//! A case's evidence log: every capture with its source, time and size, newest first; a row opens it
//! beside the list.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{Context, ImageFormat, SharedString, prelude::*, px};
use sokkel_gpui::{
    Button, Cell, ChipBar, Column, FileColumn, FileEntry, FileList, FileMark, FileMarkTone, Filed, PageHeader,
    ShellPage, Sort, SortValue, StackPlace, col, icons, order_files,
};
use tidevann_shared::Demo as _;

use crate::app::{Casework, Hand};
use crate::desk::CaseView;
use crate::dialogs::Asked;
use crate::format::Clock;
use crate::model::{Capture, SourceKind};

const ALL: &str = "all";
const NEW: &str = "new";
const FILE: &str = "file";

/// How the log is shown.
pub struct Shown {
    filter: SharedString,
    sort: Sort,
    chosen: Vec<SharedString>,
}

impl Default for Shown {
    fn default() -> Self {
        Self {
            filter: ALL.into(),
            sort: Sort::down("modified"),
            chosen: Vec::new(),
        }
    }
}

/// The format of a picture an analyst adds, by its name; none for one that cannot be drawn.
pub fn picture_format(name: &str) -> Option<ImageFormat> {
    let ending = name.rsplit_once('.')?.1.to_lowercase();
    match ending.as_str() {
        "png" => Some(ImageFormat::Png),
        "jpg" | "jpeg" => Some(ImageFormat::Jpeg),
        "webp" => Some(ImageFormat::Webp),
        "gif" => Some(ImageFormat::Gif),
        "svg" => Some(ImageFormat::Svg),
        "bmp" => Some(ImageFormat::Bmp),
        _ => None,
    }
}

/// A capture as a row of the log.
#[derive(Clone)]
struct Logged {
    file: FileEntry,
    source: &'static str,
}

impl Filed for Logged {
    fn file(&self) -> &FileEntry {
        &self.file
    }
}

fn logged(capture: &Capture, cited: &HashSet<&SharedString>, clock: &Clock) -> Logged {
    let mut file = FileEntry::new(capture.id.clone(), capture.name.clone(), capture.file())
        .size(capture.size)
        .modified(clock.when(capture.at), capture.at)
        .owner(capture.by.clone());
    if !capture.reviewed {
        file = file.mark(FileMark::new("Not reviewed"));
    }
    if cited.contains(&capture.id) {
        let mark = FileMark::new("Cited in a finding");
        file = file.mark(mark.tone(FileMarkTone::Muted).icon(icons::SCALE));
    }
    Logged {
        file,
        source: capture.came_from(),
    }
}

pub fn draw(
    app: &Casework,
    view: &CaseView,
    open: Option<SharedString>,
    hand: &Hand,
    cx: &mut Context<Casework>,
) -> ShellPage {
    let Shown { filter, sort, chosen } = &app.open.evidence;
    let id = &view.row.id;
    let clock = Clock::read(cx);
    let cited: HashSet<_> = view.findings.iter().flat_map(|finding| &finding.evidence).collect();
    let shown = view.captures.iter().filter(|capture| match filter.as_ref() {
        ALL => true,
        NEW => !capture.reviewed,
        FILE => capture.kind.is_none(),
        kind => capture.kind.is_some_and(|one| one.key() == kind),
    });
    let mut rows: Vec<_> = shown.map(|capture| logged(capture, &cited, &clock)).collect();
    order_files(&mut rows, sort, |row, column| {
        (column == "source").then(|| SortValue::from(row.source))
    });
    let picked = chosen.iter().filter(|id| rows.iter().any(|row| row.file.id == **id));
    let picked: Rc<[SharedString]> = picked.cloned().collect();

    let case = id.clone();
    let add = Button::new("add", "Add files")
        .icon(icons::FILE_PLUS)
        .on_click(hand.press(move |app, _, _| app.asked = Some(Asked::files(&case))));
    let mut header = PageHeader::new("header", "Evidence")
        .count(view.captures.len().to_string())
        .description(
            "Every capture the collectors and the analysts brought in, with its source, its time and its SHA-256. A \
             dot marks one not reviewed yet, the scales one a finding cites.",
        );
    if !picked.is_empty() {
        let ids = picked.clone();
        let review = hand.press(move |app, _, cx| {
            for id in ids.iter() {
                app.change(|rows| rows.captures.update(id, |row| row.reviewed = true), cx);
            }
            app.open.evidence.chosen.clear();
        });
        let review = Button::new("review", "Mark reviewed")
            .outline()
            .icon(icons::CHECK_CHECK)
            .on_click(review);
        header = header.action(review);
    }
    let header = header.action(add);

    let kinds = SourceKind::ALL
        .into_iter()
        .map(|kind| (Some(kind), kind.key(), kind.word()));
    let kinds = kinds
        .chain([(None, FILE, "Added by hand")])
        .filter(|(kind, ..)| view.captures.iter().any(|capture| capture.kind == *kind));
    let chips = [
        (ALL, format!("All {}", view.captures.len())),
        (NEW, format!("Not reviewed {}", view.unreviewed())),
    ];
    let chips = chips
        .into_iter()
        .chain(kinds.map(|(_, key, word)| (key, word.to_owned())));
    let chips = ChipBar::new("show", "Show", chips, filter.clone())
        .on_change(hand.hear(|app, to: &SharedString, _, _| app.open.evidence.filter = to.clone()));

    let source = Column::new("source", "Source", |row: &Logged| Cell::text(row.source).muted())
        .width(px(128.0))
        .stack(StackPlace::Secondary)
        .sort(|row| row.source);
    let case = id.clone();
    let list = FileList::new("log", "Evidence", rows)
        .sort(sort.clone())
        .on_sort(hand.hear(|app, sort: &Sort, _, _| app.open.evidence.sort = sort.clone()))
        .selected(picked.iter().cloned())
        .on_select(hand.hear(|app, ids: &[SharedString], _, _| app.open.evidence.chosen = ids.to_vec()))
        .active(open)
        .on_open(hand.hear(move |app, row: &Logged, _, _| app.go(&format!("cases/{case}/evidence/{}", row.file.id))))
        .column(source)
        .head(FileColumn::Owner, "Collected by")
        .head(FileColumn::Modified, "Captured")
        .empty("No capture here yet. The collectors bring new ones in as they run.");
    ShellPage::new()
        .child(header)
        .child(col().gap(px(12.0)).child(chips).child(list))
}

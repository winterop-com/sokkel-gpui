//! Files in a list, and the button that saves one.

use gpui::{Context, Render, SharedString, Window, prelude::*, px};
use sokkel_gpui::{
    ButtonVariant, Column, ControlSize, DownloadButton, DownloadProgress, DownloadState, FileColumn, FileEntry,
    FileField, FileKind, FileLimits, FileList, FileMark, FileMarkTone, HeldFile, RowAction, Sort, icons, order_files,
    row,
};

use crate::{Story, page, shelf, still};

fn entries() -> Vec<FileEntry> {
    let entry = |id: &'static str, name: &'static str, day: i64| {
        FileEntry::new(id, name, FileKind::of(name)).modified(format!("Nov {day}, 09:00"), day)
    };
    vec![
        entry("1", "ais-20261118-084500.txt", 18)
            .size(1_240)
            .owner("AIS collector")
            .mark(FileMark::new("Not reviewed")),
        entry("2", "north-quay-20261117.svg", 17)
            .size(48_200)
            .owner("Imagery collector")
            .mark(FileMark::new("Not reviewed"))
            .mark(
                FileMark::new("Cited in a finding")
                    .tone(FileMarkTone::Muted)
                    .icon(icons::SCALE),
            ),
        entry("3", "larkspur-extract-2026.csv", 14).size(6_310).owner("ada"),
        entry(
            "4",
            "scanned-lease-with-a-name-that-goes-on-for-longer-than-its-column.pdf",
            9,
        )
        .size(3_480_000)
        .owner("grace"),
        FileEntry::new("5", "Correspondence", FileKind::Folder).modified("Nov 2, 14:20", 2),
    ]
}

struct Log {
    sort: Sort,
    selected: Vec<SharedString>,
    open: Option<SharedString>,
}

impl Render for Log {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = entries();
        order_files(&mut rows, &self.sort, |_, _| None);
        let list = FileList::new("log", "Evidence", rows)
            .sort(self.sort.clone())
            .on_sort(cx.listener(|this, sort: &Sort, _, _| this.sort = sort.clone()))
            .selected(self.selected.clone())
            .on_select(cx.listener(|this, ids: &[SharedString], _, _| this.selected = ids.to_vec()))
            .active(self.open.clone())
            .on_open(cx.listener(|this, file: &FileEntry, _, _| this.open = Some(file.id.clone())))
            .column(Column::new("kind", "Kind", |file: &FileEntry| format!("{:?}", file.kind)).width(px(96.0)))
            .head(FileColumn::Owner, "Collected by")
            .actions(|_| vec![RowAction::new("Remove", |_, _| {}).icon(icons::TRASH_2).destructive()]);
        page().child(list)
    }
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("File list", "A log", (960.0, 360.0), |_, cx| {
            cx.new(|_| Log {
                sort: Sort::down("modified"),
                selected: vec!["3".into()],
                open: Some("2".into()),
            })
            .into()
        })
        .act("by size", |stage| stage.click("Size")),
        Story::new("File list", "Nothing", (640.0, 160.0), |_, cx| {
            still(cx, |_, _| {
                page().child(FileList::<FileEntry>::new("log", "Evidence", Vec::new()).empty("No capture here yet."))
            })
        })
        .light_only(),
        Story::new("File field", "A zone", (560.0, 480.0), |_, cx| {
            still(cx, |_, _| {
                let zone = |id: &'static str, limits: FileLimits| {
                    FileField::new(id, "Files")
                        .zone()
                        .limits(limits)
                        .on_remove(|_, _, _| {})
                };
                let sheets = FileLimits {
                    accept: vec![".csv".into(), ".json".into()],
                    max_size: Some(400_000),
                    max_files: Some(10),
                };
                let one = FileLimits {
                    max_files: Some(1),
                    ..FileLimits::default()
                };
                let held = [
                    HeldFile::new("1", "larkspur-extract-2026.csv", 6_310),
                    HeldFile::new("2", "flights.json", 480),
                ];
                page()
                    .items_stretch()
                    .child(
                        zone("held", sheets)
                            .description("The first row names the columns.")
                            .kinds("CSV or JSON")
                            .files(held),
                    )
                    .child(zone("refused", one.clone()).error(Some("Choose a file to add.")))
                    .child(zone("off", one).disabled(true))
            })
        }),
        Story::new("Download button", "States", (640.0, 400.0), |_, cx| {
            still(cx, |window, cx| {
                let half = DownloadProgress::Parts { count: 3, total: 8 };
                let button = |id: &'static str, state| {
                    DownloadButton::new(id, state)
                        .on_download(|_, _, _| {})
                        .on_cancel(|_, _, _| {})
                        .on_pause(|_, _, _| {})
                        .on_resume(|_, _, _| {})
                        .on_remove(|_, _, _| {})
                };
                page()
                    .child(shelf("Idle", window, cx).child(button("idle", DownloadState::Idle)))
                    .child(shelf("Running", window, cx).child(button("running", DownloadState::Running(half))))
                    .child(
                        shelf("Compact", window, cx)
                            .child(button("small", DownloadState::Idle).compact())
                            .child(button("small-kept", DownloadState::Kept).compact()),
                    )
                    .child(shelf("Paused", window, cx).child(button("paused", DownloadState::Paused(half))))
                    .child(
                        shelf("Kept", window, cx).child(
                            button("kept", DownloadState::Kept)
                                .words("Export", "Exported")
                                .kept_detail(Some("harbor-sweep.md, 2.9 KB".into())),
                        ),
                    )
                    .child(
                        shelf("Refused", window, cx).child(
                            row().child(
                                button("refused", DownloadState::Idle)
                                    .variant(ButtonVariant::Outline)
                                    .size(ControlSize::Sm)
                                    .error(Some("The disk is full.".into())),
                            ),
                        ),
                    )
            })
        }),
    ]
}

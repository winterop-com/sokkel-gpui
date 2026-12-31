//! Files in a list and as tiles, and the button that saves one.

use std::sync::Arc;

use gpui::{AnyView, App, Context, Image, ImageFormat, ImageSource, Render, SharedString, Window, div, prelude::*, px};
use sokkel_gpui::{
    ButtonVariant, Column, ControlSize, DownloadButton, DownloadProgress, DownloadState, DragData, FileColumn,
    FileEntry, FileField, FileGrid, FileKind, FileLimits, FileList, FileMark, FileMarkTone, FileTile, HeldFile,
    RowAction, Sort, icons, order_files, row,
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

const DUSK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 120" width="320" height="240"><rect width="160" height="120" fill="#f4a261"/><circle cx="112" cy="62" r="15" fill="#fbe3a4"/><rect y="66" width="160" height="54" fill="#35506f"/><path d="M30 92h22l-4 5H34zM40 74v17H31z" fill="#f3ead8"/><path d="M96 100h26l-5 5h-16zM108 82v17l10-1z" fill="#f3ead8"/></svg>"##;
const LIGHTHOUSE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 120" width="320" height="240"><rect width="160" height="120" fill="#a8d8ea"/><circle cx="128" cy="25" r="8" fill="#fdf3d0"/><rect y="72" width="160" height="48" fill="#1f9bb8"/><path d="M0 62l58-12 22 14v56H0z" fill="#4f7149"/><path d="M46 52l2-26h6l2 26z" fill="#f8f4ec"/><path d="M47 40h8l1 6H46zM48 28h6l1 5h-7z" fill="#c8443c"/></svg>"##;
const CHART: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 120" width="320" height="240"><rect width="160" height="120" fill="#f8fafc"/><path d="M16 12v92h132" stroke="#c3cad3" fill="none"/><path d="M16 92l18-8 14 3 16-16 16 4 16-18 16 2 16-24 16-7" stroke="#2f7fd8" stroke-width="2" fill="none"/></svg>"##;

fn picture(name: &str) -> Option<ImageSource> {
    let svg = match name {
        "harbor-at-dusk.png" => DUSK,
        "north-quay.jpg" => LIGHTHOUSE,
        "throughput.png" => CHART,
        _ => return None,
    };
    let image = Image::from_bytes(ImageFormat::Svg, svg.as_bytes().to_vec());
    Some(Arc::new(image).into())
}

fn folder() -> Vec<FileEntry> {
    let entry = |name: &'static str, size: u64, when: &'static str| {
        FileEntry::new(name, name, FileKind::of(name))
            .size(size)
            .modified(when, None)
    };
    vec![
        FileEntry::new("exports", "exports", FileKind::Folder).modified("Nov 4, 02:01", None),
        entry("exports-2026-10-31.zip", 31_000_000, "Nov 1, 00:30"),
        entry("harbor-at-dusk.png", 2_800_000, "Nov 2, 18:44"),
        entry("orders-2026-11-04.csv", 48_200, "Nov 4, 02:00").mark(FileMark::new("Not reviewed")),
        entry("README.md", 342, "Nov 1, 09:15"),
        entry("review-q3.pdf", 912_000, "Oct 12, 13:05"),
        entry("run-summary.json", 1_240, "Nov 4, 02:01"),
        entry("north-quay.jpg", 3_100_000, "Nov 2, 11:20"),
        entry("sync-inventory.yaml", 228, "Oct 29, 16:50"),
        entry("throughput.png", 184_000, "Nov 4, 08:15"),
    ]
}

struct Folder {
    selected: Vec<SharedString>,
    open: Option<SharedString>,
}

impl Render for Folder {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let grid = FileGrid::new("folder", "Harbor", folder())
            .thumbnail(|file: &FileEntry| picture(&file.name))
            .selected(self.selected.clone())
            .on_select(cx.listener(|this, ids: &[SharedString], _, _| this.selected = ids.to_vec()))
            .active(self.open.clone())
            .on_open(cx.listener(|this, file: &FileEntry, _, _| this.open = Some(file.id.clone())))
            .drag_kind("file");
        page().child(grid)
    }
}

fn folder_view(cx: &mut App, selected: &[&'static str]) -> AnyView {
    let selected = selected.iter().map(|id| SharedString::from(*id)).collect();
    let open = Some("review-q3.pdf".into());
    cx.new(|_| Folder { selected, open }).into()
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("File grid", "Tiles", (900.0, 460.0), |_, cx| {
            folder_view(cx, &["north-quay.jpg"])
        }),
        Story::new("File grid", "Nothing selected", (720.0, 640.0), |_, cx| {
            folder_view(cx, &[])
        })
        .light_only()
        .act("hover", |stage| stage.hover("README.md"))
        .act("focus", |stage| stage.keys("tab right right"))
        .act("grip", |stage| stage.keys("tab right right tab")),
        Story::new("File grid", "On a phone", (390.0, 560.0), |_, cx| folder_view(cx, &[]))
            .phone()
            .light_only(),
        Story::new("File grid", "Nothing", (640.0, 120.0), |_, cx| {
            still(cx, |_, _| {
                page().child(FileGrid::<FileEntry>::new("none", "Harbor", Vec::new()))
            })
        })
        .light_only(),
        Story::new("File tile", "States", (900.0, 260.0), |_, cx| {
            still(cx, |_, _| {
                let tile = |id: &'static str, name: &'static str| {
                    let file = FileEntry::new(id, name, FileKind::of(name))
                        .size(48_200)
                        .modified("Nov 4, 02:00", None);
                    FileTile::new(id, file).thumbnail(picture(name)).on_open(|_, _, _| {})
                };
                let marked = FileEntry::new("marks", "orders-2026-11-04.csv", FileKind::Table)
                    .mark(FileMark::new("Not reviewed"))
                    .mark(FileMark::new("Flagged").tone(FileMarkTone::Critical).icon(icons::FLAG));
                let tiles = [
                    tile("rest", "harbor-at-dusk.png"),
                    tile("selected", "north-quay.jpg")
                        .selected(true)
                        .on_select(|_, _, _| {}),
                    tile("near", "README.md").selecting(true).on_select(|_, _, _| {}),
                    tile("active", "throughput.png").active(true),
                    FileTile::new("marks", marked).drag(DragData::new("file", "marks", "orders-2026-11-04.csv")),
                ];
                page().child(
                    row()
                        .w_full()
                        .items_start()
                        .gap(px(12.0))
                        .children(tiles.map(|tile| div().flex_1().min_w_0().child(tile))),
                )
            })
        })
        .act("focus", |stage| stage.keys("tab"))
        .act("checkbox", |stage| stage.keys("tab tab tab tab tab")),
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

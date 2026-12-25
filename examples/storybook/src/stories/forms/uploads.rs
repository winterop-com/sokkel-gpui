//! Files dropped on a page, and on their way up.

use gpui::{SharedString, div, prelude::*, px};
use sokkel_gpui::{DropZone, FileEntry, FileKind, FileLimits, FileList, Upload, UploadState, UploadTray, row};

use crate::{Story, page, still};

fn uploads(over: bool) -> Vec<Upload> {
    let state = |share: f64, done: UploadState| if over { done } else { UploadState::Uploading(share) };
    vec![
        Upload::new(
            "1",
            "larkspur-extract-2026.csv",
            4_810_000,
            state(0.62, UploadState::Done),
        ),
        Upload::new("2", "north-quay-20261117.svg", 48_200, UploadState::Done),
        Upload::new(
            "3",
            "harbor-visit-with-a-name-that-goes-on.mov",
            812_000_000,
            state(0.08, UploadState::Failed("Larger than the 500 MB a file may be".into())),
        ),
    ]
}

fn tray(id: &'static str, over: bool) -> UploadTray {
    UploadTray::new(id, uploads(over))
        .on_retry(|_, _, _| {})
        .on_cancel(|_, _, _| {})
        .on_clear(|_, _| {})
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("Upload tray", "On their way and done", (720.0, 520.0), |_, cx| {
            still(cx, |_, _| {
                row()
                    .items_start()
                    .gap(px(24.0))
                    .child(tray("going", false))
                    .child(tray("over", true))
            })
        })
        .act("folded", |stage| stage.click("Fold the uploads")),
        Story::new("Drop zone", "Over a list", (640.0, 280.0), |_, cx| {
            still(cx, |_, _| {
                let files = ["larkspur-extract-2026.csv", "north-quay-20261117.svg"]
                    .map(|name| FileEntry::new(name, name, FileKind::of(name)).size(48_200));
                let zone = DropZone::new("zone")
                    .limits(FileLimits {
                        accept: vec![SharedString::from(".csv")],
                        ..FileLimits::default()
                    })
                    .detail("The files go into harbor.")
                    .on_files(|_, _, _| {})
                    .child(FileList::new("files", "Files", files.to_vec()));
                page().p_0().w_full().child(div().w_full().child(zone))
            })
        })
        .act("over", |stage| {
            let at = stage.find("north-quay-20261117.svg").center();
            stage.hold_files(&["/no/such/orders-2026-11.csv"], at);
        }),
    ]
}

use std::sync::{Arc, OnceLock};

use gpui::{AnyView, App, ImageSource, RenderImage, SharedString, prelude::*, px};
use image::{Frame, Rgba, RgbaImage};
use sokkel_gpui::{
    AttachmentFile, AttachmentList, ControlSize, FileKind, FilePreview, ImageLightbox, LightboxImage, col, row,
};

use crate::{Story, still};

const ROWS: &str = "row,order,field,problem\n112,ord-20418,currency,missing\n113,ord-20419,currency,missing\n\
240,ord-20546,total,not a number\n241,ord-20547,total,not a number\n377,ord-20683,customer,unknown id\n\
512,ord-20818,currency,missing\n";
const TIMINGS: &str =
    r#"{"job": "rebuild-index", "before": {"minutes": 19}, "after": {"minutes": 6}, "documents": 184213}"#;
const RULES: &str = "# What validate checks\ncurrency:\n  required: true\n  oneOf: [NOK, EUR, USD]\ntotal:\n  min: 0\n";

/// Hills over water, the sun as far across as `at` says.
fn view(at: usize) -> ImageSource {
    static VIEWS: OnceLock<[Arc<RenderImage>; 3]> = OnceLock::new();
    let views = VIEWS.get_or_init(|| [0.25, 0.5, 0.75].map(|sun| Arc::new(paint(sun))));
    ImageSource::Render(views[at].clone())
}

fn paint(sun: f32) -> RenderImage {
    let (wide, high) = (600, 400);
    let image = RgbaImage::from_fn(wide, high, |x, y| {
        let (x, y) = (x as f32 / wide as f32, y as f32 / high as f32);
        let hill = 0.55 - 0.12 * (x * 9.0 + sun * 7.0).sin() - 0.05 * (x * 23.0).sin();
        let near = ((x - sun) * 1.5).hypot(y - 0.25) < 0.08;
        // blue, green, red: the order gpui's own pictures have
        let [r, g, b] = match () {
            () if near && y < hill => [250, 214, 150],
            () if y > 0.72 => [46, 92, 128],
            () if y > hill => [38, 62, 82],
            () => [(150.0 + 70.0 * y) as u8, (178.0 + 20.0 * y) as u8, 214],
        };
        Rgba([b, g, r, 255])
    });
    RenderImage::new(vec![Frame::new(image)])
}

fn attachments() -> impl IntoElement {
    let file = |id: &'static str, name: &'static str, detail: &'static str, kind| {
        AttachmentFile::new(id, name).detail(detail).kind(kind)
    };
    let files = || {
        [
            file("plan", "cutover-plan.csv", "CSV, 312 B", FileKind::Table),
            file(
                "rules",
                "validate-rules-for-import-orders-in-juniper.yaml",
                "Code, 1 KB",
                FileKind::Code,
            ),
            file("quay", "quay-at-dawn.jpg", "Image, 402 KB", FileKind::Image).image(view(0)),
        ]
    };
    let going = [
        file("half", "orders-2026-11.csv", "CSV, 8.2 MB", FileKind::Table).uploading(Some(0.4)),
        file("some", "site-visit.zip", "Archive", FileKind::Archive).uploading(None),
    ];
    col()
        .w_full()
        .gap(px(20.0))
        .child(
            AttachmentList::new("kept", files())
                .on_open(|_, _, _| {})
                .on_download(|_, _, _| {}),
        )
        .child(
            AttachmentList::new("going", going)
                .on_cancel(|_, _, _| {})
                .on_remove(|_, _, _| {}),
        )
        .child(
            AttachmentList::new("small", files())
                .size(ControlSize::Sm)
                .on_remove(|_, _, _| {}),
        )
}

fn previews() -> impl IntoElement {
    let half = || col().flex_1().min_w_0().gap(px(16.0));
    let preview = |id: &'static str, name: &'static str, kind, text: &'static str| {
        FilePreview::new(id, name, kind)
            .text(SharedString::from(text))
            .max_rows(4)
    };
    row()
        .w_full()
        .items_start()
        .gap(px(24.0))
        .child(
            half()
                .child(preview("table", "rejected-rows.csv", FileKind::Table, ROWS))
                .child(FilePreview::new("picture", "quay-at-dawn.jpg", FileKind::Image).picture(view(1))),
        )
        .child(
            half()
                .child(preview("json", "rebuild-index.json", FileKind::Json, TIMINGS))
                .child(preview("code", "validate-rules.yaml", FileKind::Code, RULES))
                .child(FilePreview::new("none", "site-visit.zip", FileKind::Archive)),
        )
}

fn lightbox(open: bool, cx: &mut App) -> AnyView {
    still(cx, move |_, _| {
        let names = ["quay-at-dawn.jpg", "lighthouse.jpg", "islands-from-the-roof.jpg"];
        let images = || {
            names
                .into_iter()
                .enumerate()
                .map(|(at, name)| LightboxImage::new(view(at), name))
        };
        row()
            .gap(px(8.0))
            .children(names.into_iter().enumerate().map(|(at, name)| {
                ImageLightbox::new(("photo", at), view(at), name)
                    .images(images(), at)
                    .width(px(160.0))
                    .default_open(open && at == 1)
            }))
    })
}

pub fn stories() -> Vec<Story> {
    vec![
        Story::new("AttachmentList", "", (560.0, 500.0), |_, cx| {
            still(cx, |_, _| attachments())
        })
        .act("hover", |stage| stage.hover("Open cutover-plan.csv")),
        Story::new("FilePreview", "", (900.0, 600.0), |_, cx| still(cx, |_, _| previews())),
        Story::new("FilePreview", "pdf", (480.0, 200.0), |_, cx| {
            still(cx, |_, _| {
                FilePreview::new("pdf", "mooring-lease.pdf", FileKind::Pdf).path("/files/mooring-lease.pdf")
            })
        }),
        Story::new("ImageLightbox", "", (560.0, 170.0), |_, cx| lightbox(false, cx))
            .light_only()
            .act("focus", |stage| {
                stage.activate();
                stage.keys("tab");
            }),
        Story::new("ImageLightbox", "open", (900.0, 600.0), |_, cx| lightbox(true, cx))
            .light_only()
            .act("closer", |stage| {
                stage.activate();
                stage.keys("right + +");
            }),
    ]
}

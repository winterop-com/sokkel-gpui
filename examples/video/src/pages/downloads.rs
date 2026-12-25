//! The videos kept on this device: played or let go.

use gpui::{Div, SharedString, div, prelude::*, px};
use sokkel_gpui::{
    Cell, Column, Empty, PageHeader, RelativeTime, RowAction, Sort, StackPlace, Table, TextExt as _, TextRole, Weight,
    col, icons, row, tokens,
};

use crate::app::{Hand, VideoSite};
use crate::catalog::{Video, video_by_id};
use crate::clips::Stills;
use crate::data::Download;
use crate::format::{bytes_of, clock_of, plural};
use crate::parts::page;

#[derive(Clone)]
struct Kept {
    video: &'static Video,
    download: Download,
}

fn columns(stills: Stills) -> [Column<Kept>; 5] {
    [
        Column::drawn("video", "Video", move |kept: &Kept, window, cx| {
            let t = tokens(window, cx);
            let video = kept.video;
            let still = sokkel_gpui_media::Artwork::picture(stills.of(video)).wide();
            let words = col()
                .min_w_0()
                .child(div().truncate().weight(&t, Weight::Medium).child(video.title))
                .child(
                    div()
                        .truncate()
                        .text_role(&t, TextRole::Help)
                        .text_color(t.color("muted-foreground"))
                        .child(video.channel().name),
                );
            Cell::element(
                row()
                    .min_w_0()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_none()
                            .w(px(80.0))
                            .aspect_ratio(16.0 / 9.0)
                            .child(still.rounded(t.radius("mini"))),
                    )
                    .child(words),
            )
        })
        .share(px(256.0), 1.0)
        .free_title()
        .sort(|kept| kept.video.title),
        Column::new("length", "Length", |kept: &Kept| clock_of(kept.video.duration))
            .width(px(96.0))
            .stack(StackPlace::End)
            .sort(|kept| kept.video.duration),
        Column::new("quality", "Quality", |kept: &Kept| kept.download.rendition.label())
            .width(px(96.0))
            .sort(|kept| f64::from(kept.download.rendition.size().1)),
        Column::new("size", "Size", |kept: &Kept| bytes_of(kept.download.bytes))
            .width(px(96.0))
            .sort(|kept| kept.download.bytes as f64),
        Column::drawn("at", "Downloaded", |kept: &Kept, _, _| {
            let id = SharedString::from(format!("at-{}", kept.video.id));
            Cell::element(RelativeTime::new(id, kept.download.at))
        })
        .width(px(144.0))
        .sort(|kept| kept.download.at as f64),
    ]
}

pub fn draw(app: &VideoSite, hand: &Hand) -> Div {
    let kept = app.keeps.downloads.rows().iter().filter_map(|download| {
        Some(Kept {
            video: video_by_id(&download.id)?,
            download: download.clone(),
        })
    });
    let kept: Vec<_> = kept.collect();
    let count = plural(kept.len(), "video");
    let header = PageHeader::new("header", "Downloads").count(format!("{count}, {}", bytes_of(app.keeps.downloaded())));
    let acts = hand.clone();
    let actions = move |kept: &Kept| {
        let video = kept.video;
        vec![
            RowAction::new("Play", acts.act(move |app, _, _| app.watch(video, None))).icon(icons::PLAY),
            RowAction::new("Save the file", |_, _| {})
                .icon(icons::SAVE)
                .reason(SharedString::from(
                    "Each picture is painted as it plays: there is no file",
                )),
            RowAction::new(
                "Remove the download",
                acts.act(move |app, window, cx| app.remove_download(video, window, cx)),
            )
            .icon(icons::TRASH_2)
            .destructive()
            .apart(),
        ]
    };
    let nothing = Empty::new("nothing", "No downloads")
        .description("Download a video from its page, and it is kept on this device to watch without the site.");
    let table = Table::new(
        "downloads",
        "Downloads",
        kept,
        |kept| kept.video.id.into(),
        columns(app.stills.clone()),
    )
    .named(|kept: &Kept| kept.video.title)
    .auto_rows()
    .fill()
    .actions(actions)
    .on_open(hand.hear(|app, kept: &Kept, _, _| app.watch(kept.video, None)))
    .default_sort(Sort::down("at"))
    .compact()
    .empty_element(nothing);
    page().h_full().child(header).child(table)
}

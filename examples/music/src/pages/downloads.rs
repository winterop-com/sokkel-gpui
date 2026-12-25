//! The albums kept on this device and those coming in, each removed from its button, or all at once.

use gpui::{AnyElement, div, prelude::*, px};
use sokkel_gpui::{
    Button, ButtonVariant, Cell, Column, ControlSize, DownloadButton, DownloadProgress, DownloadState, PageHeader,
    RelativeTime, RowAction, StackPlace, Table, icons, row,
};
use sokkel_gpui_media::Artwork;

use super::leads;
use crate::app::{Hand, Music};
use crate::catalog::{Album, album_by_id, artist_name, format_bytes};
use crate::data::Download;
use crate::dialogs::Asked;
use crate::player::Start;
use crate::songs::{download, nothing};

#[derive(Clone)]
struct Line {
    row: Download,
    album: &'static Album,
}

fn state_button(line: &Line, hand: &Hand) -> DownloadButton {
    let state = match line.row.kept() {
        true => DownloadState::Kept,
        false => DownloadState::Running(DownloadProgress::Parts {
            count: line.row.done,
            total: line.row.total,
        }),
    };
    let id = &line.album.id;
    let remove = || {
        let id = id.clone();
        hand.press(move |app, _, _| app.library.remove_download(&id))
    };
    let fetch = id.clone();
    DownloadButton::new("state", state)
        .size(ControlSize::Sm)
        .variant(ButtonVariant::Ghost)
        .kept_detail(Some(format!("On this device, {}", format_bytes(line.row.bytes)).into()))
        .on_download(hand.press(move |app, _, cx| download(app, &fetch, cx)))
        .on_cancel(remove())
        .on_remove(remove())
}

fn columns(hand: &Hand) -> [Column<Line>; 5] {
    let hand = hand.clone();
    [
        Column::drawn("album", "Album", |line: &Line, _, _| {
            let cover = Artwork::of(line.album.cover).rounded(px(4.0));
            Cell::element(
                row()
                    .min_w_0()
                    .gap(px(8.0))
                    .child(div().size(px(32.0)).flex_none().child(cover))
                    .child(div().min_w_0().truncate().child(line.album.title.clone())),
            )
        })
        .share(px(224.0), 1.4)
        .free_title()
        .sort(|line| line.album.title.clone()),
        Column::new("artist", "Artist", |line: &Line| artist_name(&line.album.artist))
            .share(px(128.0), 1.0)
            .stack(StackPlace::Secondary)
            .sort(|line| artist_name(&line.album.artist)),
        Column::new("size", "Size", |line: &Line| match line.row.kept() {
            true => format_bytes(line.row.bytes),
            false => "\u{2026}".to_owned(),
        })
        .width(px(96.0))
        .end()
        .stack(StackPlace::Secondary)
        .sort(|line| line.row.bytes),
        Column::drawn("at", "Kept", |line: &Line, _, _| match line.row.kept() {
            true => Cell::element(RelativeTime::new("at", line.row.at)),
            false => Cell::text("Now"),
        })
        .width(px(128.0))
        .stack(StackPlace::Secondary)
        .sort(|line| line.row.at as f64),
        Column::drawn("state", "State", move |line: &Line, _, _| {
            Cell::element(state_button(line, &hand))
        })
        .width(px(176.0))
        .stack(StackPlace::End),
    ]
}

fn actions(line: &Line, hand: &Hand) -> Vec<RowAction> {
    let (play, remove) = (line.album.id.clone(), line.album.id.clone());
    let play = hand.act(move |app, _, cx| app.play_album(&play, Start::InOrder(0), cx));
    let remove = hand.act(move |app, _, _| app.library.remove_download(&remove));
    let label = if line.row.kept() { "Remove" } else { "Cancel" };
    vec![
        RowAction::new("Play", play).icon(icons::PLAY),
        RowAction::new(label, remove).icon(icons::TRASH_2).destructive(),
    ]
}

pub fn draw(app: &Music, hand: &Hand) -> Vec<AnyElement> {
    let line = |row: &Download| {
        let album = album_by_id(&row.album)?;
        Some(Line {
            row: row.clone(),
            album,
        })
    };
    let lines: Vec<_> = app.library.downloads.iter().filter_map(line).collect();
    let kept: Vec<_> = lines.iter().filter(|line| line.row.kept()).collect();
    let bytes = format_bytes(kept.iter().map(|line| line.row.bytes).sum());
    let mut count = format!("{} albums, {bytes}", kept.len());
    if kept.len() < lines.len() {
        count += &format!(", {} coming in", lines.len() - kept.len());
    }
    let header = PageHeader::new("header", "Downloads")
        .count(count)
        .description("Albums kept on this device play without the server.");
    if lines.is_empty() {
        let says = "Open an album and press Download to keep it on this device.";
        let out = leads("Browse the albums", "albums", hand);
        let nothing = nothing(icons::CLOUD_DOWNLOAD, "Nothing downloaded yet", says, out);
        return vec![header.into_any_element(), nothing.into_any_element()];
    }
    let clear = Button::new("clear", "Remove all")
        .size(ControlSize::Sm)
        .outline()
        .icon(icons::TRASH_2)
        .on_click(hand.press(|app, _, _| app.asked = Some(Asked::ClearDownloads)));
    let acts = hand.clone();
    let table = Table::new(
        "downloads",
        "Downloads",
        lines,
        |line| line.album.id.clone(),
        columns(hand),
    )
    .named(|line| line.album.title.to_string())
    .on_open(hand.hear(|app, line: &Line, _, _| {
        use tidevann_shared::Demo as _;
        app.go(&format!("albums/{}", line.album.id));
    }))
    .actions(move |line| actions(line, &acts));
    vec![header.action(clear).into_any_element(), table.into_any_element()]
}
